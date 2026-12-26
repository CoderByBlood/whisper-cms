//! Which beginning and which end of a component belong together: those in the same element
//! (specs/036-content-components research R3).

use application::markup::{UseFault, Used};
use domain::component::{Components, Found, stands_in};

use super::{Document, Kind, Tag, mark, number};
use crate::tags::Token;

/// A body whose components are paired.
pub(crate) struct Paired {
    /// The body. Between a beginning and its end, every element that ends there began there.
    pub(super) tokens: Vec<Token>,
    pub(super) tags: Vec<Tag>,
    /// What each tag came to.
    pub(super) fates: Vec<Fate>,
}

/// What a tag came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    /// A beginning with its end, or one without anything in it. It can be shown, as far as its place goes.
    Whole,
    /// An end that has its beginning.
    End,
    /// An end whose beginning is told as a mistake, or a beginning that is one for this reason.
    Wrong(Option<UseFault>),
}

/// `document` with its components paired.
pub(crate) fn paired(document: Document, components: &Components) -> Paired {
    let Document { tokens, tags, .. } = document;
    let tokens = without_paragraphs(tokens, &tags, components);
    let mut pairing = Pairing {
        components,
        fates: { tags.iter() }
            .map(|tag| Fate::Wrong(tag.in_words.then_some(UseFault::InText)))
            .collect(),
        tags: &tags,
        levels: Vec::new(),
        kept: Vec::with_capacity(tokens.len()),
    };
    for token in tokens {
        pairing.token(token);
    }
    pairing.cut(0);
    let Pairing { fates, kept, .. } = pairing;
    Paired {
        tokens: kept,
        tags,
        fates,
    }
}

/// Whether `token` shows something.
pub(super) fn is_something(token: &Token) -> bool {
    match token {
        Token::Text(text) => !text.trim().is_empty(),
        other => matches!(other, Token::Open(..)),
    }
}

/// `tokens` with components for blocks outside of paragraphs: Markdown puts a tag that is not alone on its line into
/// one. What is between their tags gets paragraphs of its own (research R2).
fn without_paragraphs(tokens: Vec<Token>, tags: &[Tag], components: &Components) -> Vec<Token> {
    let is_block = |token: &Token| {
        let tag = number(token).and_then(|number| tags.get(number));
        tag.filter(|tag| tag.is_block(components))
    };
    let mut kept = Vec::with_capacity(tokens.len());
    let mut rest = tokens.into_iter();
    while let Some(token) = rest.next() {
        if !matches!(&token, Token::Open(name, _) if name == "p") {
            kept.push(token);
            continue;
        }
        let end = { rest.as_slice().iter() }.position(
            |token| matches!(token, Token::Open(name, _) | Token::Close(name) if name == "p"),
        );
        let paragraph = { rest.as_slice().get(..end.unwrap_or_default()) }.unwrap_or_default();
        if !paragraph.iter().any(|token| is_block(token).is_some())
            || !stands_apart(paragraph, &is_block)
        {
            kept.push(token);
            continue;
        }
        let mut open = false;
        for inner in rest.by_ref().take(end.unwrap_or_default()) {
            if is_block(&inner).is_some() {
                close_paragraph(&mut kept, &mut open);
                kept.push(inner);
            } else if open || !is_something(&inner) {
                kept.push(inner);
            } else {
                kept.push(token.clone());
                open = true;
                kept.push(match inner {
                    Token::Text(text) => Token::Text(text.trim_start().to_owned()),
                    other => other,
                });
            }
        }
        close_paragraph(&mut kept, &mut open);
        // The end of the paragraph itself, if it has one: the next can begin without it.
        if let Some(Token::Close(_)) = rest.as_slice().first() {
            rest.next();
        }
    }
    kept
}

/// Ends the paragraph that is `open` in `kept`.
fn close_paragraph(kept: &mut Vec<Token>, open: &mut bool) {
    if std::mem::take(open) {
        if let Some(Token::Text(text)) = kept.last_mut() {
            text.truncate(text.trim_end().len());
        }
        kept.push(Token::Close("p".to_owned()));
    }
}

/// Whether `paragraph` is only components for blocks, so that everything it shows is between the tags of one: also
/// if it has only the beginning, or only the end. No element is around a part of them.
fn stands_apart<'t>(paragraph: &[Token], is_block: &impl Fn(&Token) -> Option<&'t Tag>) -> bool {
    let kinds = || paragraph.iter().filter_map(is_block).map(|tag| tag.kind);
    // The ends without a beginning here, before which everything is inside.
    let mut depth = 0_usize;
    let mut ends = 0_usize;
    for kind in kinds() {
        match kind {
            Kind::Open => depth += 1,
            Kind::Close if depth == 0 => ends += 1,
            Kind::Close => depth -= 1,
            Kind::Single => {}
        }
    }
    let mut depth = ends;
    let mut elements = 0_usize;
    for token in paragraph {
        if let Some(tag) = is_block(token) {
            match tag.kind {
                Kind::Open => depth += 1,
                Kind::Close => depth = depth.saturating_sub(1),
                Kind::Single => {}
            }
            if elements > 0 {
                return false;
            }
        } else if depth == 0 && is_something(token) {
            return false;
        }
        match token {
            Token::Open(name, _) if number(token).is_none() && !is_void(name) => elements += 1,
            Token::Close(_) => elements = elements.saturating_sub(1),
            _ => {}
        }
    }
    true
}

/// Whether the element `name` has no end tag.
fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Whether the element `name` ends by itself where the one around it does.
fn ends_itself(name: &str) -> bool {
    matches!(
        name,
        "p" | "li"
            | "dd"
            | "dt"
            | "tr"
            | "td"
            | "th"
            | "tbody"
            | "thead"
            | "tfoot"
            | "option"
            | "optgroup"
            | "colgroup"
            | "caption"
            | "rp"
            | "rt"
    )
}

/// The elements that the beginning of `name` ends, and those beyond which it does not look for them.
fn ended_by(name: &str) -> (&'static [&'static str], &'static [&'static str]) {
    match name {
        "li" => (&["li"], &["ol", "ul", "menu"]),
        "dd" | "dt" => (&["dd", "dt"], &["dl"]),
        "td" | "th" => (&["td", "th"], &["table"]),
        "tr" => (&["tr"], &["table"]),
        "tbody" | "tfoot" | "thead" => (&["tbody", "tfoot", "thead", "caption"], &["table"]),
        "option" => (&["option"], &["select", "datalist"]),
        "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog"
        | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "form"
        | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hgroup" | "hr" | "main"
        | "menu" | "nav" | "ol" | "p" | "pre" | "search" | "section" | "summary" | "table"
        | "ul" => (&["p"], &["button", "table", "td", "th", "caption"]),
        _ => (&[], &[]),
    }
}

/// Something that began and has not ended: an element, or the component whose tag has this number.
enum Level {
    Element(String),
    Component(usize),
}

impl Level {
    /// The name of the element, if it is one of `names`.
    fn is_one(&self, names: &[&str]) -> bool {
        matches!(self, Self::Element(name) if names.contains(&name.as_str()))
    }
}

struct Pairing<'a> {
    components: &'a Components,
    tags: &'a [Tag],
    fates: Vec<Fate>,
    levels: Vec<Level>,
    kept: Vec<Token>,
}

impl Pairing<'_> {
    fn token(&mut self, token: Token) {
        if let Some(number) = number(&token) {
            let kind = self.tags.get(number).map(|tag| tag.kind);
            match kind {
                Some(Kind::Close) => self.end(number),
                _ => self.begin(number, kind == Some(Kind::Single)),
            }
            return;
        }
        match &token {
            Token::Text(_) => {}
            Token::Open(name, _) => {
                let (ends, bounds) = ended_by(name);
                let inside = { self.levels.iter().rev() }.take_while(|level| {
                    matches!(level, Level::Element(_)) && !level.is_one(bounds)
                });
                if let Some(back) = inside.map(|level| level.is_one(ends)).position(|is| is) {
                    self.levels.truncate(self.levels.len() - back - 1);
                }
                if !is_void(name) {
                    self.levels.push(Level::Element(name.clone()));
                }
            }
            Token::Close(name) => {
                let at = { self.levels.iter() }.rposition(|level| level.is_one(&[name]));
                match at {
                    Some(at) => self.cut(at),
                    // It ends nothing in the body. In the inside of a component it would end a part of the form.
                    None if self.is_inside() => return,
                    None => {}
                }
            }
        }
        self.kept.push(token);
    }

    /// Whether this is between the tags of a component.
    fn is_inside(&self) -> bool {
        self.levels
            .iter()
            .any(|level| matches!(level, Level::Component(_)))
    }

    /// Ends everything from the level `at` on. A component there has no end in its element.
    fn cut(&mut self, at: usize) {
        for level in self.levels.drain(at.min(self.levels.len())..) {
            if let Level::Component(number) = level {
                set(
                    &mut self.fates,
                    number,
                    Fate::Wrong(Some(UseFault::Unclosed)),
                );
            }
        }
    }

    /// The beginning of the component `number`, or one without anything in it.
    fn begin(&mut self, number: usize, single: bool) {
        let fate = if self.stands(number) {
            Fate::Whole
        } else {
            Fate::Wrong(Some(UseFault::InText))
        };
        set(&mut self.fates, number, fate);
        if !single {
            self.levels.push(Level::Component(number));
        }
        self.kept.push(mark(number));
    }

    /// Whether the component `number` can stand here.
    fn stands(&self, number: usize) -> bool {
        let inline = match self.tags.get(number).map(|tag| &tag.used) {
            Some(Used::Component(tag)) => match self.components.find(tag) {
                Found::Component(_, component) => component.is_inline(),
                // It is not shown anyway.
                _ => return true,
            },
            Some(Used::Pattern(_)) | None => false,
        };
        let around = self.levels.iter().filter_map(|level| match level {
            Level::Element(name) => Some(name.as_str()),
            // Its inside is a part of a sentence.
            Level::Component(number) => { self.tags.get(*number) }
                .filter(|tag| !tag.is_block(self.components))
                .map(|_| "span"),
        });
        stands_in(around, inline)
    }

    /// The end of a component, the tag `number`.
    fn end(&mut self, number: usize) {
        let used = self.tags.get(number).map(|tag| &tag.used);
        let begins = |(at, level): (usize, &Level)| match level {
            Level::Component(begin) => {
                let one = self.tags.get(*begin).map(|tag| &tag.used);
                let is = one
                    .zip(used)
                    .is_some_and(|(one, other)| is_same(one, other));
                is.then_some((at, *begin))
            }
            Level::Element(_) => None,
        };
        let Some((at, begin)) = { self.levels.iter().enumerate().rev() }.find_map(begins) else {
            set(
                &mut self.fates,
                number,
                Fate::Wrong(Some(UseFault::Unopened)),
            );
            return;
        };
        let after = self.levels.get(at + 1..).unwrap_or_default();
        let ended = after.iter().map(|level| match level {
            Level::Element(name) if ends_itself(name) => Some(Token::Close(name.clone())),
            _ => None,
        });
        if let Some(ended) = ended.rev().collect::<Option<Vec<_>>>() {
            self.kept.extend(ended);
            self.levels.truncate(at);
            set(&mut self.fates, number, Fate::End);
            self.kept.push(mark(number));
        } else {
            // Something that began in it goes on after it.
            self.levels.remove(at);
            set(
                &mut self.fates,
                begin,
                Fate::Wrong(Some(UseFault::Unclosed)),
            );
        }
    }
}

/// Whether the end `other` can be that of `one`: an end has no name of a pattern.
fn is_same(one: &Used, other: &Used) -> bool {
    match (one, other) {
        (Used::Pattern(_), Used::Pattern(_)) => true,
        _ => one == other,
    }
}

/// Makes `fate` that of the tag `number`.
fn set(fates: &mut [Fate], number: usize, fate: Fate) {
    let _ = { fates.get_mut(number) }.map(|place| std::mem::replace(place, fate));
}
