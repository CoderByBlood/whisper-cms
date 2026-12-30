//! Rough random templates: pieces that are dangerous together, as nobody would write them
//! (specs/089-page-feed-repairs research R14). A template engine refuses most of them. In the page of each that
//! it accepts, no value may change what a browser runs, loads, or takes for a tag.

use domain::template::Value;

use super::{HOSTILE, INVALID, Random, allowed};
use crate::tree::{Part, read};

/// A random theme of three templates, and two contexts for it that differ only in their values.
#[derive(Clone, Debug, PartialEq)]
pub struct Rough {
    /// The names and texts: `page`, which builds on `base` or not, `base`, and the partial `part`.
    pub templates: [(&'static str, String); 3],
    /// Values that try to become code.
    pub hostile: Value,
    /// Values that are only a word.
    pub plain: Value,
}

/// The number of values that a context has, `v0` and on.
const VALUES: usize = 4;

/// Elements that make a browser read what follows in another way, and ordinary ones.
const ELEMENTS: [&str; 30] = [
    "svg",
    "svg",
    "svg",
    "math",
    "foreignObject",
    "foreignObject",
    "desc",
    "mi",
    "mtext",
    "annotation-xml",
    "select",
    "option",
    "table",
    "td",
    "p",
    "p",
    "div",
    "b",
    "a",
    "g",
    "br",
    "img",
    "font",
    "template",
    "frameset",
    "frame",
    "li",
    "button",
    "form",
    "input",
];

/// Elements whose content is text somewhere.
const TEXTUAL: [&str; 8] = [
    "title", "title", "script", "script", "style", "textarea", "noscript", "iframe",
];

/// Pieces that fit nowhere, or anywhere.
const PIECES: [&str; 46] = [
    "<!--",
    "-->",
    "--!>",
    "<!-->",
    "<!--->",
    "<![CDATA[",
    "]]>",
    "<",
    "</",
    ">",
    "/>",
    "\"",
    "'",
    "=",
    " ",
    "</svg>",
    "</math>",
    "</foreignObject>",
    "</select>",
    "</p>",
    "</br>",
    "</title>",
    "</script>",
    "</script ",
    "</style>",
    "<title/>",
    "<script/>",
    "<script>",
    "<title>",
    "<svg/>",
    "<p/>",
    "<svg>",
    "<select>",
    "<plaintext>",
    "<?a",
    "<!doctype html>",
    " on",
    "click",
    " href",
    "<a ",
    "&",
    "&#58",
    "&colon;",
    ";",
    ":",
    "/",
];

/// The names of attributes, in parts that something can stand between.
const NAMES: [&[&str]; 20] = [
    &["ti", "tle"],
    &["title"],
    &["class"],
    &["hr", "ef"],
    &["href"],
    &["href"],
    &["src"],
    &["xlink:href"],
    &["srcset"],
    &["on", "click"],
    &["onclick"],
    &["style"],
    &["srcdoc"],
    &["hx-", "get"],
    &["data-hx-get"],
    &["hx-vals"],
    &["hx-on:", "click"],
    &["http-", "equiv"],
    &["content"],
    &["value"],
];

/// Parts of the value of an attribute.
const PARTS: [&str; 18] = [
    "refresh",
    "0;url=",
    "java",
    "script",
    "javascript",
    "https",
    "tel",
    ":",
    "&colon;",
    "&#58;",
    "&#x3a",
    "&amp;",
    "&",
    "/",
    "#",
    " ",
    "x",
    ",",
];

/// What a piece of a template may use of the others.
#[derive(Clone, Copy, Debug, Default)]
struct Uses {
    part: bool,
    block: bool,
}

/// The rough random templates of `seed`, always the same for the same seed.
///
/// ```
/// use testkit::random_templates::rough;
///
/// assert_eq!(rough(7), rough(7));
/// assert_ne!(rough(7).templates, rough(8).templates);
/// ```
#[must_use]
pub fn rough(seed: u64) -> Rough {
    let mut random = Random(seed);
    // The partial and the layout are used by some pages only, so most of them are empty or small.
    let part = random.content(1, Uses::default());
    let blocks = random.once_in(3);
    let (page, base) = if blocks {
        let shows = random.once_in(2);
        let page = format!(
            "{{% extends \"base\" %}}{}{}",
            random.block("a", shows),
            random.block("b", !shows)
        );
        let base = format!(
            "{}{}{}",
            random.block("a", false),
            random.content(1, Uses::default()),
            random.block("b", false)
        );
        (page, base)
    } else {
        let uses = Uses {
            part: true,
            block: false,
        };
        (random.content(2, uses), String::new())
    };
    let values: Vec<String> = (0..VALUES).map(|_| random.attack()).collect();
    let context = |values: &[String]| {
        let values = values.iter().enumerate();
        let values = values.map(|(at, value)| (format!("v{at}"), Value::text(value)));
        let fixed = [
            ("on", Value::text("yes")),
            ("two", Value::list([Value::text("a"), Value::text("b")])),
        ];
        let fixed = fixed.map(|(name, value)| (name.to_owned(), value));
        Value::Fields(std::sync::Arc::new(values.chain(fixed).collect()))
    };
    Rough {
        templates: [("page", page), ("base", base), ("part", part)],
        hostile: context(&values),
        plain: context(&vec!["a".to_owned(); VALUES]),
    }
}

/// What a browser runs, loads from an address that is not permitted, takes for a tag or a comment, or reads as
/// a style in `page`, in order.
///
/// ```
/// use testkit::random_templates::code;
///
/// assert_eq!(code("<p title=\"a\">b"), code("<p title=\"javascript:c\">d"));
/// assert_ne!(code("<a href=\"/a\">b"), code("<a href=\"javascript:c\">b"));
/// ```
#[must_use]
pub fn code(page: &str) -> Vec<String> {
    let mut found = Vec::new();
    look(&read(page), &mut found);
    found
}

/// Adds the code in `part` to `found`.
fn look(part: &Part, found: &mut Vec<String>) {
    let Part::Element(name, attributes, parts) = part else {
        found.extend(match part {
            Part::Comment(text) => Some(format!("<!--{text}")),
            Part::Element(..) | Part::Text(_) => None,
        });
        return;
    };
    found.push(format!("<{name}"));
    let refresh = attributes
        .iter()
        .any(|(name, value)| name == "http-equiv" && value.eq_ignore_ascii_case("refresh"));
    for (attribute, value) in attributes {
        let attribute = attribute.as_str();
        let plain = attribute.strip_prefix("data-").unwrap_or(attribute);
        let runs = attribute.starts_with("on")
            || ["style", "srcdoc"].contains(&attribute)
            || plain.starts_with("hx-on")
            || plain == "hx-vals"
            || (refresh && attribute == "content");
        let leads = ["href", "src", "xlink:href"].contains(&attribute) || plain == "hx-get";
        // Browsers leave out the spaces in front of an address.
        let address = value.trim_start_matches(|one: char| one <= ' ');
        let leads = leads && !allowed(value) && !address.starts_with(INVALID);
        let shown = if runs || leads { value } else { "" };
        found.push(format!("{attribute}={shown}"));
    }
    let raw = ["script", "style", "noscript", "iframe", "plaintext"].contains(&name.as_str());
    for part in parts {
        match part {
            Part::Text(text) if raw => found.push(text.clone()),
            _ => look(part, found),
        }
    }
    found.push(format!("</{name}"));
}

impl Random {
    fn one<T: Copy>(&mut self, all: &[T], other: T) -> T {
        all.get(self.below(all.len())).copied().unwrap_or(other)
    }

    /// Whether something happens that does once in `count` times.
    fn once_in(&mut self, count: usize) -> bool {
        self.below(count) == 0
    }

    /// A value that tries to become code.
    fn attack(&mut self) -> String {
        const SHORT: [&str; 8] = [
            "colon",
            "#58",
            "script",
            "javascript",
            "javascript:x",
            "x",
            "s",
            ":x",
        ];
        if self.once_in(2) {
            self.one(&SHORT, "x").to_owned()
        } else {
            self.one(&HOSTILE, "<").to_owned()
        }
    }

    fn output(&mut self) -> String {
        format!("{{{{ v{} }}}}", self.below(VALUES))
    }

    /// Something of a template that shows nothing.
    fn nothing(&mut self) -> &'static str {
        self.one(&["{# #}", "{#- -#}", "{% set q = 1 %}", ""], "")
    }

    /// `text` within a tag of the template, sometimes.
    fn within(&mut self, text: String) -> String {
        match self.below(20) {
            0 => format!("{{% if on %}}{text}{{% endif %}}"),
            1 => format!("{{% if off %}}{text}{{% endif %}}"),
            2 => format!(
                "{{% if off %}}{text}{{% else %}}{}{{% endif %}}",
                self.piece()
            ),
            3 => format!("{{% for one in two %}}{text}{{% endfor %}}"),
            4 => format!("{{% with q = 1 %}}{text}{{% endwith %}}"),
            _ => text,
        }
    }

    /// The block `name`, which shows the layout's too when it `shows` that.
    fn block(&mut self, name: &str, shows: bool) -> String {
        let layout = if shows { "{{ super() }}" } else { "" };
        let uses = Uses {
            part: shows,
            block: shows,
        };
        let content = self.content(1, uses);
        format!("{{% block {name} %}}{layout}{content}{{% endblock %}}")
    }

    fn piece(&mut self) -> String {
        self.one(&PIECES, "<").to_owned()
    }

    /// Some HTML, `depth` elements deep at most.
    fn content(&mut self, depth: usize, uses: Uses) -> String {
        let mut content = String::new();
        for _ in 0..self.below(4) {
            let next = match self.below(14) {
                // Most of these end nothing and begin nothing, so they are seldom within a tag of the template.
                0 => {
                    content.push_str(&self.piece());
                    continue;
                }
                1 if uses.part => "{% include \"part\" %}".to_owned(),
                2 if uses.block && self.once_in(3) => self.block("c", false),
                3..=5 => self.output(),
                6 | 7 => self.textual(),
                _ if depth > 0 => self.element(depth, uses),
                _ => "x".to_owned(),
            };
            content.push_str(&self.within(next));
        }
        content
    }

    fn element(&mut self, depth: usize, uses: Uses) -> String {
        let name = self.one(&ELEMENTS, "p");
        let (first, rest) = name.split_at(1);
        let split = if self.once_in(12) { self.nothing() } else { "" };
        let open = format!("<{first}{split}{rest} {}", self.attributes());
        if self.once_in(12) {
            return format!("{open}/>");
        }
        let content = self.content(depth - 1, uses);
        let close = if self.once_in(12) {
            String::new()
        } else {
            format!("</{name}>")
        };
        format!("{open}>{content}{close}")
    }

    fn textual(&mut self) -> String {
        let name = self.one(&TEXTUAL, "title");
        let content: String = (0..self.below(4))
            .map(|_| match self.below(5) {
                0 if name == "title" || name == "textarea" || self.once_in(8) => self.output(),
                1 => self.piece(),
                _ => "x".to_owned(),
            })
            .collect();
        let close = if self.once_in(12) {
            String::new()
        } else {
            format!("</{name}>")
        };
        format!("<{name}>{content}{close}")
    }

    fn attributes(&mut self) -> String {
        const CODE: [&str; 5] = ["on", "style", "srcdoc", "hx-vals", "hx-on:"];
        (0..self.below(3))
            .map(|_| {
                let parts: Vec<&str> = self.one(&NAMES, &["title"]).to_vec();
                let code = parts
                    .first()
                    .is_some_and(|first| CODE.iter().any(|one| first.starts_with(one)));
                let name = if self.once_in(6) {
                    parts.join(self.nothing())
                } else {
                    parts.concat()
                };
                let quote = self.one(&["\"", "\"", "\"", "\"", "'", ""], "\"");
                // The guard refuses every value there, so there are only a few.
                let seldom = code || quote.is_empty();
                let value: String = (0..=self.below(3))
                    .map(|_| {
                        let part = if self.once_in(if seldom { 40 } else { 2 }) {
                            self.output()
                        } else {
                            self.one(&PARTS, "x").to_owned()
                        };
                        self.within(part)
                    })
                    .collect();
                let spaces = if self.once_in(8) { " " } else { "" };
                let whole = format!(" {name}{spaces}={quote}{value}{quote}");
                self.within(whole)
            })
            .collect()
    }
}
