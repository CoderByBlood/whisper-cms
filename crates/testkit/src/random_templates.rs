//! Random templates with an output in every place where a template may show a value, filled with
//! hostile values, and what a browser must find in their pages (specs/023-template-engine SC-001,
//! FR-010; `data-model.md` States of escaping).

use domain::template::Value;

use crate::random_modules::next;

mod rough;

pub use rough::{Rough, code, rough};

/// Values that try to add markup, an attribute, or script, or to leave the place they are shown in.
pub const HOSTILE: [&str; 30] = [
    "<script>alert(1)</script>",
    "\"><img src=x onerror=alert(1)>",
    "' onmouseover='alert(1)",
    "javascript:alert(1)",
    " JaVaScRiPt:alert(1)",
    "\tjava\nscript:alert(1)",
    "\u{1}javascript:alert(1)",
    "data:text/html,<b>x</b>",
    "vbscript:x",
    "https://example.com/a?b=1&c=2#d",
    "mailto:a@example.com",
    "/a/b?c#d",
    "a.png 1x, b.png 2x",
    "</title><script>x</script>",
    "</textarea><b>",
    "</style></svg></math>",
    "--><!--<!-- x",
    "<![CDATA[x]]>",
    "{{ x }}{% if %}",
    "&amp;&lt;&#106;&#x3C;",
    "&#106;avascript:x",
    "%3Cscript%3E",
    "a=b c=d",
    "`${x}`",
    "\\\"\\'",
    "\u{2028}\u{2029}\u{feff}",
    "é 漢字 🙂",
    "<svg onload=alert(1)>",
    "<math><mi>x</mi></math>",
    "=",
];

/// The address that an address with a scheme that is not allowed becomes.
pub const INVALID: &str = "about:invalid#whisper";

/// What a browser's tokenizer finds in a page: a start tag with its attributes in order of name,
/// an end tag, or text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    /// A start tag, in small letters.
    Open(String, Vec<(String, String)>),
    /// An end tag, in small letters.
    Close(String),
    /// Text, its character references read.
    Text(String),
}

/// A random template, the context that fills it, and the pieces of its page.
#[derive(Clone, Debug, PartialEq)]
pub struct RandomTemplate {
    /// The template's text.
    pub text: String,
    /// The values `v0`, `v1`, … of its outputs.
    pub context: Value,
    /// What a browser must find in its page.
    pub pieces: Vec<Piece>,
}

/// The places of a value, each a template with `V` for the output: what it is, and how a value
/// reads back there.
#[derive(Clone, Copy)]
enum Place {
    /// In text: `<b>V</b>`.
    Text(&'static str),
    /// In a quoted attribute: `<span title="xV">`, with what comes before the value.
    Attribute(&'static str, &'static str, char, &'static str),
    /// At the start of an address: its scheme is checked.
    UrlStart(&'static str, &'static str),
    /// After the start of an address: it is percent-encoded.
    UrlPart,
    /// In `srcset`.
    Srcset,
    /// In the text of an element of SVG.
    Foreign,
    /// In `xlink:href` of an element of SVG.
    ForeignUrl,
}

/// Every place, with the tags and attributes that show it.
const PLACES: [Place; 14] = [
    Place::Text("b"),
    Place::Text("TITLE"),
    Place::Text("textarea"),
    Place::Text("li"),
    Place::Attribute("span", "title", '"', ""),
    Place::Attribute("span", "class", '\'', ""),
    Place::Attribute("P", "DATA-X", '"', "x "),
    Place::Attribute("input", "value", '\'', "a&amp;"),
    Place::UrlStart("a", "href"),
    Place::UrlStart("IMG", "SRC"),
    Place::UrlPart,
    Place::Srcset,
    Place::Foreign,
    Place::ForeignUrl,
];

/// The random template of `seed`, always the same for the same seed.
#[must_use]
pub fn template(seed: u64) -> RandomTemplate {
    let mut random = Random(seed);
    let mut text = String::new();
    let mut values = Vec::new();
    let mut pieces = Vec::new();
    for index in 0..=random.below(5) {
        let place = PLACES
            .get(random.below(PLACES.len()))
            .copied()
            .unwrap_or(Place::Text("b"));
        let value = random.value();
        let output = format!("{{{{ v{index} }}}}");
        let shown = show(place, &output, &value, &mut pieces);
        let wrapped = match random.below(4) {
            0 => format!("{{% if v{index} %}}{shown}{{% endif %}}"),
            1 => format!("{{% for one in range(1) %}}{shown}{{% endfor %}}"),
            _ => shown,
        };
        text.push_str(&wrapped);
        values.push((format!("v{index}"), Value::text(&value)));
    }
    RandomTemplate {
        text,
        context: Value::Fields(std::sync::Arc::new(values.into_iter().collect())),
        pieces,
    }
}

/// The template of `place` with `output` in it, adding the pieces that `value` gives there.
fn show(place: Place, output: &str, value: &str, pieces: &mut Vec<Piece>) -> String {
    let open = |name: &str, attributes: &[(&str, String)]| {
        Piece::Open(
            name.to_ascii_lowercase(),
            attributes
                .iter()
                .map(|(name, value)| (name.to_ascii_lowercase(), value.clone()))
                .collect(),
        )
    };
    let close = |name: &str| Piece::Close(name.to_ascii_lowercase());
    match place {
        Place::Text(tag) => {
            pieces.extend([open(tag, &[]), Piece::Text(value.to_owned()), close(tag)]);
            format!("<{tag}>{output}</{tag}>")
        }
        Place::Attribute(tag, attribute, quote, before) => {
            let read = format!("{}{value}", before.replace("&amp;", "&"));
            pieces.extend([open(tag, &[(attribute, read)]), close(tag)]);
            format!("<{tag} {attribute}={quote}{before}{output}{quote}></{tag}>")
        }
        Place::UrlStart(tag, attribute) => {
            let read = if allowed(value) {
                value.to_owned()
            } else {
                INVALID.to_owned()
            };
            pieces.extend([open(tag, &[(attribute, read)]), close(tag)]);
            format!("<{tag} {attribute}=\"{output}\"></{tag}>")
        }
        Place::UrlPart => {
            pieces.extend([
                open("a", &[("href", format!("/tags/{}", percent(value)))]),
                close("a"),
            ]);
            format!("<a href=\"/tags/{output}\"></a>")
        }
        Place::Srcset => {
            let read = if srcset_allowed(value) {
                value.to_owned()
            } else {
                INVALID.to_owned()
            };
            pieces.push(open("img", &[("srcset", read)]));
            format!("<img srcset='{output}'>")
        }
        Place::Foreign => {
            pieces.extend([
                open("svg", &[]),
                open("title", &[]),
                Piece::Text(value.to_owned()),
                close("title"),
                close("svg"),
            ]);
            format!("<svg><title>{output}</title></svg>")
        }
        Place::ForeignUrl => {
            let read = if allowed(value) {
                value.to_owned()
            } else {
                INVALID.to_owned()
            };
            pieces.extend([
                open("svg", &[]),
                open("a", &[("xlink:href", read)]),
                close("a"),
                close("svg"),
            ]);
            format!("<svg><a xlink:href=\"{output}\"></a></svg>")
        }
    }
}

/// Whether `address` has an allowed scheme or none, as research R3 reads it: without the controls
/// and spaces at its start and the tabs and line breaks anywhere, the part before a `:` that comes
/// before any `/`, `?`, or `#` is `http`, `https`, `mailto`, or `tel`, in any case.
#[must_use]
pub fn allowed(address: &str) -> bool {
    let read: String = address
        .trim_start_matches(|one: char| one <= ' ')
        .chars()
        .filter(|one| !matches!(one, '\t' | '\n' | '\r'))
        .collect();
    let end = read.find(['/', '?', '#']).unwrap_or(read.len());
    read.get(..end)
        .and_then(|head| head.split_once(':'))
        .is_none_or(|(scheme, _)| {
            ["http", "https", "mailto", "tel"].contains(&scheme.to_ascii_lowercase().as_str())
        })
}

/// Whether every address of the `srcset` `set` is [`allowed`], each with no descriptor or a number
/// and `w` or `x`.
fn srcset_allowed(set: &str) -> bool {
    set.split(',').all(|candidate| {
        let candidate = candidate.trim_matches(|one: char| one.is_ascii_whitespace());
        let (address, descriptor) = candidate
            .split_once(|one: char| one.is_ascii_whitespace())
            .unwrap_or((candidate, ""));
        let descriptor = descriptor.trim_matches(|one: char| one.is_ascii_whitespace());
        let number = descriptor.strip_suffix(['w', 'x']).unwrap_or_default();
        allowed(address)
            && (descriptor.is_empty()
                || (!number.is_empty() && number.parse::<f64>().is_ok_and(f64::is_finite)))
    })
}

/// `text` with every byte but ASCII letters, digits, `-`, `.`, `_`, `~`, and `/` as `%XX`.
#[must_use]
pub fn percent(text: &str) -> String {
    text.bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"-._~/".contains(&byte) {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

/// A source of random choices.
struct Random(u64);

impl Random {
    /// A number below `count`, which is more than zero.
    fn below(&mut self, count: usize) -> usize {
        let count = u64::try_from(count).unwrap_or(u64::MAX);
        usize::try_from(next(&mut self.0) % count).unwrap_or_default()
    }

    /// A hostile value, a random one of up to 12 characters, or both together.
    fn value(&mut self) -> String {
        let hostile = HOSTILE
            .get(self.below(HOSTILE.len()))
            .copied()
            .unwrap_or("<");
        match self.below(3) {
            0 => hostile.to_owned(),
            1 => self.characters(),
            _ => format!("{}{hostile}", self.characters()),
        }
    }

    /// One to 12 characters: printable ASCII, tabs and line breaks, and others up to U+1FFFF.
    fn characters(&mut self) -> String {
        (0..=self.below(12))
            .map(|_| {
                let code = match self.below(4) {
                    0 | 1 => 0x20 + self.below(0x5F),
                    2 => [0x09, 0x0A].get(self.below(2)).copied().unwrap_or(0x0A),
                    _ => 0xA0 + self.below(0x1_FF5F),
                };
                u32::try_from(code)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or('\u{FFFD}')
            })
            .collect()
    }
}
