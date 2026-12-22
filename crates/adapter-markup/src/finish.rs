//! The second step: addresses lead where the caller says, every heading gets an anchor, and
//! identifiers are unique (specs/016-content-rendering research R4, R6, R7).

use std::collections::{BTreeMap, BTreeSet};

use application::markup::LinkAnswer;
use domain::html::{AddressUse, Anchor, OutlineEntry, PermittedHtml};

use crate::tags::{Pair, Token};

/// Marks a link that leads nowhere, until the sanitizer has read it. Taking its tags out before
/// that would change how the elements around it are read: each link ends the one before it.
pub(crate) const NOWHERE: &str = "data-nowhere";

/// Answers where an address leads.
pub(crate) trait Answer: FnMut(&str, AddressUse) -> LinkAnswer {}
impl<F: FnMut(&str, AddressUse) -> LinkAnswer> Answer for F {}

/// The value of the attribute `name`.
pub(crate) fn value<'a>(attributes: &'a [Pair], name: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(found, _)| found == name)
        .map(|(_, value)| value.as_str())
}

/// The addresses in a `srcset`, each with the size written after it.
pub(crate) fn candidates(srcset: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = srcset;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
        if rest.is_empty() {
            return found;
        }
        let end = rest
            .find(|c: char| c.is_ascii_whitespace())
            .unwrap_or(rest.len());
        let (address, after) = rest.split_at(end);
        let alone = address.trim_end_matches(',');
        if alone.len() < address.len() {
            found.push((alone, ""));
            rest = after;
        } else {
            let (size, after) = after.split_once(',').unwrap_or((after, ""));
            found.push((address, size.trim()));
            rest = after;
        }
    }
}

/// Whether the `input` with `attributes` is one that is permitted: the box of a task in a list,
/// which cannot be changed, unless the site permits other ones.
pub(crate) fn permits_input(permitted: &PermittedHtml, attributes: &[Pair]) -> bool {
    permitted.permits_attribute("input", "type", "text")
        || (value(attributes, "type") == Some("checkbox")
            && value(attributes, "disabled").is_some())
}

/// The heading level of `name`.
fn level(name: &str) -> Option<u8> {
    match name {
        "h1" => Some(1),
        "h2" => Some(2),
        "h3" => Some(3),
        "h4" => Some(4),
        "h5" => Some(5),
        "h6" => Some(6),
        _ => None,
    }
}

/// `tokens` with every address that is permitted answered, and an anchor on every heading.
pub(crate) fn resolve(
    tokens: Vec<Token>,
    permitted: &PermittedHtml,
    answer: &mut impl Answer,
) -> Vec<Token> {
    let mut resolved = Vec::with_capacity(tokens.len());
    for token in tokens {
        let Token::Open(name, mut attributes) = token else {
            resolved.push(token);
            continue;
        };
        if name == "input" && !permits_input(permitted, &attributes) {
            continue;
        }
        attributes.retain(|(attribute, _)| attribute != NOWHERE);
        let alternative = value(&attributes, "alt").unwrap_or_default().to_owned();
        let (attributes, lost) = answered(&name, attributes, permitted, answer);
        resolved.push(match (name.as_str(), lost) {
            ("a", true) => Token::Open(name, vec![(NOWHERE.to_owned(), String::new())]),
            ("img", true) => Token::Text(alternative),
            _ => Token::Open(name, attributes),
        });
    }
    anchors(&mut resolved);
    resolved
}

/// `attributes` of the element `name` with their addresses answered, without those that lead
/// nowhere; and whether its `href` or `src` is one of them.
fn answered(
    name: &str,
    attributes: Vec<Pair>,
    permitted: &PermittedHtml,
    answer: &mut impl Answer,
) -> (Vec<Pair>, bool) {
    let mut lost = false;
    let kept = attributes
        .into_iter()
        .filter_map(|(attribute, written)| {
            let used = PermittedHtml::address_use(&attribute)
                .filter(|_| permitted.permits_attribute(name, &attribute, &written));
            let Some(used) = used else {
                return Some((attribute, written));
            };
            if attribute == "srcset" {
                let led: Vec<String> = candidates(&written)
                    .into_iter()
                    .filter_map(|(address, size)| match answer(address, used) {
                        LinkAnswer::Leads(to) => Some(format!("{to} {size}").trim().to_owned()),
                        LinkAnswer::Nowhere => None,
                    })
                    .collect();
                return (!led.is_empty()).then(|| (attribute, led.join(", ")));
            }
            match answer(&written, used) {
                LinkAnswer::Leads(to) => Some((attribute, to)),
                LinkAnswer::Nowhere => {
                    lost = lost || matches!(attribute.as_str(), "href" | "src");
                    None
                }
            }
        })
        .collect();
    (kept, lost)
}

/// `tokens`, which are well formed, without what would change the page around them and without the
/// links that lead nowhere, each identifier given once, and an anchor on every heading; and the
/// outline.
pub(crate) fn tidy(tokens: Vec<Token>) -> (Vec<Token>, Vec<OutlineEntry>) {
    let mut tokens = contained(tokens);
    let outline = anchors(&mut tokens);
    (tokens, outline)
}

/// The lists whose entries [`contained`] looks after.
const LISTS: [&str; 4] = ["dl", "menu", "ol", "ul"];

/// The elements that an entry `name` of a list has to be inside: a browser that meets one
/// elsewhere ends the entry that a theme put the content in.
pub(crate) fn lists_of(name: &str) -> &'static [&'static str] {
    match name {
        "li" => &["menu", "ol", "ul"],
        "dd" | "dt" => &["dl"],
        _ => &[],
    }
}

/// `tokens` without the tags of links that lead nowhere and of list entries outside a list, and
/// without the line endings that start a `<pre>`, of which a browser drops one each time it reads
/// them.
pub(crate) fn contained(tokens: Vec<Token>) -> Vec<Token> {
    let mut kept: Vec<Token> = Vec::with_capacity(tokens.len());
    let mut open: BTreeMap<&str, usize> = BTreeMap::new();
    // Whether each link that is open leads somewhere.
    let mut links: Vec<bool> = Vec::new();
    for mut token in tokens {
        let keep = match &mut token {
            Token::Open(name, attributes) if name == "a" => {
                let leads = value(attributes, NOWHERE).is_none();
                links.push(leads);
                leads
            }
            Token::Close(name) if name == "a" => links.pop().unwrap_or_default(),
            Token::Open(name, _) | Token::Close(name) if !lists_of(name).is_empty() => {
                let count = |list: &&str| open.get(list).copied().unwrap_or_default();
                lists_of(name).iter().map(count).sum::<usize>() > 0
            }
            Token::Open(name, _) => {
                if let Some(list) = LISTS.into_iter().find(|list| list == name) {
                    *open.entry(list).or_default() += 1;
                }
                true
            }
            Token::Close(name) => {
                if let Some(count) = open.get_mut(name.as_str()) {
                    *count -= 1;
                }
                true
            }
            Token::Text(text) => {
                if matches!(kept.last(), Some(Token::Open(name, _)) if name == "pre") {
                    let trimmed = text.trim_start_matches('\n').len();
                    text.drain(..text.len() - trimmed);
                }
                !text.is_empty()
            }
        };
        if keep {
            kept.push(token);
        }
    }
    kept
}

/// Removes identifiers that are empty, have spaces, or were given before, gives each heading
/// without one its anchor, and returns the outline.
fn anchors(tokens: &mut [Token]) -> Vec<OutlineEntry> {
    let mut taken: BTreeSet<String> = BTreeSet::new();
    for token in tokens.iter_mut() {
        if let Token::Open(_, attributes) = token {
            attributes.retain(|(name, id)| {
                name != "id"
                    || (!id.is_empty()
                        && !id.contains(char::is_whitespace)
                        && taken.insert(id.clone()))
            });
        }
    }
    let mut next: BTreeMap<Anchor, u32> = BTreeMap::new();
    let mut outline = Vec::new();
    let mut texts = headings(tokens).into_iter();
    for token in tokens {
        if let Token::Open(name, attributes) = token
            && let Some(level) = level(name)
        {
            let text = texts.next().unwrap_or_default();
            let anchor = if let Some(own) = value(attributes, "id") {
                Anchor::written(own)
            } else {
                let anchor = free(&Anchor::of(&text), &mut taken, &mut next);
                attributes.push(("id".to_owned(), anchor.to_string()));
                anchor
            };
            outline.push(OutlineEntry {
                level,
                text,
                anchor,
            });
        }
    }
    outline
}

/// `anchor`, or the first free one with a number after it; `next` holds the number to go on with.
fn free(anchor: &Anchor, taken: &mut BTreeSet<String>, next: &mut BTreeMap<Anchor, u32>) -> Anchor {
    let number = next.entry(anchor.clone()).or_default();
    loop {
        let wanted = match *number {
            0 => anchor.clone(),
            number => anchor.numbered(number),
        };
        *number += 1;
        if taken.insert(wanted.to_string()) {
            return wanted;
        }
    }
}

/// The text of each heading in `tokens`. The mark of a footnote is not part of it.
fn headings(tokens: &[Token]) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut open = false;
    let mut in_mark = false;
    for token in tokens {
        match token {
            Token::Open(name, attributes) => {
                if level(name).is_some() {
                    open = true;
                    found.push(String::new());
                }
                in_mark = in_mark
                    || (name == "sup" && value(attributes, "class") == Some("footnote-ref"));
            }
            Token::Close(name) => {
                open = open && level(name).is_none();
                in_mark = in_mark && name != "sup";
            }
            Token::Text(text) => {
                if let Some(heading) = found.last_mut().filter(|_| open && !in_mark) {
                    heading.push_str(text);
                }
            }
        }
    }
    for heading in &mut found {
        *heading = heading.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    found
}
