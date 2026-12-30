//! The in-memory fake of the `InsertionMarkup` port.

use application::feeds::{CheckedFeed, FeedFault, FeedMarkup, FeedPlaces, FeedRules};
use application::proposals::{InsertionMarkup, PagePlaces};
use domain::feed::FeedFormat;
use domain::html::{AddressUse, PermittedHtml};

use super::FakeFeedMarkup;

/// Reads the simple HTML of tests: tags whose attributes are in double quotes, comments, and the
/// elements `script`, `style`, `title`, and `textarea`, whose content is text.
#[derive(Clone, Copy, Debug, Default)]
pub struct FakeInsertionMarkup;

/// A piece of HTML.
enum Piece<'a> {
    /// A tag, with where it begins and ends in the HTML.
    Tag {
        start: usize,
        end: usize,
        text: &'a str,
    },
    Text(&'a str),
    /// What begins as a tag or a comment and does not end.
    Unfinished,
}

/// The elements whose content is text.
const TEXT_ONLY: [&str; 4] = ["script", "style", "title", "textarea"];

/// The elements that have no end tag.
const VOID: [&str; 4] = ["br", "hr", "img", "input"];

/// Where `part` is in `html` from `from` on, in any case.
fn find(html: &str, from: usize, part: &str) -> Option<usize> {
    let rest = html.get(from..).map(str::to_ascii_lowercase);
    rest.and_then(|rest| rest.find(part))
        .map(|found| from + found)
}

/// The end of the tag that begins at `start`: after the first `>` outside quotation marks.
fn tag_end(html: &str, start: usize) -> Option<usize> {
    let mut quoted = false;
    let mut rest = html.get(start..).unwrap_or_default().char_indices();
    rest.find_map(|(at, c)| {
        quoted ^= c == '"';
        (c == '>' && !quoted).then_some(start + at + 1)
    })
}

/// The name of a tag, in lower case, with its `/` when it is an end tag.
fn name(tag: &str) -> String {
    let inner = tag.trim_start_matches('<');
    let end = |c: char| c.is_ascii_whitespace() || c == '>';
    let name = inner.split(end).next().unwrap_or_default();
    name.to_ascii_lowercase()
}

fn pieces(html: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut at = 0;
    while let Some(rest) = html.get(at..).filter(|rest| !rest.is_empty()) {
        if rest.starts_with("<!--") {
            let Some(end) = find(html, at, "-->") else {
                pieces.push(Piece::Unfinished);
                break;
            };
            at = end + 3;
        } else if rest.starts_with('<') {
            let Some(end) = tag_end(html, at) else {
                pieces.push(Piece::Unfinished);
                break;
            };
            let text = html.get(at..end).unwrap_or_default();
            let name = name(text);
            pieces.push(Piece::Tag {
                start: at,
                end,
                text,
            });
            at = if TEXT_ONLY.contains(&name.as_str()) {
                find(html, end, &format!("</{name}")).unwrap_or(html.len())
            } else {
                end
            };
        } else {
            let end = find(html, at, "<").unwrap_or(html.len());
            pieces.push(Piece::Text(html.get(at..end).unwrap_or_default()));
            at = end;
        }
    }
    pieces
}

/// Whether `permitted` permits the start tag `tag` of the element `name`.
fn permits(permitted: &PermittedHtml, name: &str, tag: &str) -> bool {
    let attributes = tag.trim_end_matches('>').split_once(' ');
    let attributes = attributes.map_or("", |(_, attributes)| attributes);
    permitted.permits(name)
        && attributes
            .split("\" ")
            .filter(|written| !written.is_empty())
            .all(|written| {
                let (attribute, value) = written.split_once("=\"").unwrap_or((written, ""));
                let value = value.trim_end_matches('"');
                permitted.permits_attribute(name, attribute, value)
                    && PermittedHtml::address_use(attribute)
                        .is_none_or(|used: AddressUse| used.accepts(value))
            })
}

/// Whether the only relation of the link `tag` is `canonical`.
fn is_canonical(tag: &str) -> bool {
    let tag = tag.to_ascii_lowercase();
    let relation = tag
        .split_once(" rel=\"")
        .and_then(|(_, after)| after.split_once('"'));
    relation.is_some_and(|(relation, _)| relation.trim().eq_ignore_ascii_case("canonical"))
}

/// What is put into feeds, as [`FakeFeedMarkup`] does it.
impl FeedMarkup for FakeInsertionMarkup {
    fn check(&self, text: String, rules: &FeedRules<'_>) -> Result<CheckedFeed, FeedFault> {
        FakeFeedMarkup.check(text, rules)
    }

    fn feed_places(&self, feed: &str, format: FeedFormat) -> FeedPlaces {
        FakeFeedMarkup.feed_places(feed, format)
    }
}

impl InsertionMarkup for FakeInsertionMarkup {
    fn snippet(&self, html: &str, permitted: &PermittedHtml) -> Option<String> {
        let mut open: Vec<String> = Vec::new();
        let mut whole = String::new();
        for piece in pieces(html) {
            match piece {
                Piece::Unfinished => return None,
                Piece::Text(text) => whole.push_str(text),
                Piece::Tag { text, .. } => {
                    let name = name(text);
                    if let Some(closed) = name.strip_prefix('/') {
                        // An end without its beginning is left out.
                        let from = open.iter().rposition(|one| one == closed);
                        for name in open.drain(from.unwrap_or(open.len())..).rev() {
                            whole.extend(["</", &name, ">"]);
                        }
                    } else if permits(permitted, &name, text) {
                        whole.push_str(text);
                        if !VOID.contains(&name.as_str()) {
                            open.push(name);
                        }
                    } else {
                        return None;
                    }
                }
            }
        }
        for name in open.iter().rev() {
            whole.extend(["</", name, ">"]);
        }
        Some(whole)
    }

    fn places(&self, page: &str) -> PagePlaces {
        let mut places = PagePlaces::default();
        let mut in_head = false;
        for piece in pieces(page) {
            if let Piece::Tag { start, end, text } = piece {
                match name(text).as_str() {
                    "link" if in_head && is_canonical(text) => places.canonical.push(start..end),
                    "head" => places.head_start = places.head_start.or(Some(end)),
                    "/head" => places.head_end = places.head_end.or(Some(start)),
                    "body" => places.body_start = places.body_start.or(Some(end)),
                    "/body" => places.body_end = Some(start),
                    _ => {}
                }
                match name(text).as_str() {
                    "head" => in_head = true,
                    "/head" | "body" => in_head = false,
                    _ => {}
                }
            }
        }
        places
    }
}
