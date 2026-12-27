//! The tags of a template as a tree, and the rules of the language (research R2,
//! contracts/template-languages.md).

use application::configuration::ProblemCode;
use domain::template::{FILTERS, TESTS, TemplateLimits};

use crate::lex::{Delimited, Item, Kind, Token};

/// A problem that the guard found, at an offset of the template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) code: ProblemCode,
    pub(crate) at: usize,
    pub(crate) message: String,
    pub(crate) help: Option<String>,
}

impl Found {
    pub(crate) fn new(
        code: ProblemCode,
        at: usize,
        message: impl Into<String>,
        help: &str,
    ) -> Self {
        Self {
            code,
            at,
            message: message.into(),
            help: Some(help.to_owned()),
        }
    }
}

/// A call of `asset` in a template.
pub(crate) struct Asset<'s> {
    /// The offset of the call.
    pub(crate) at: usize,
    /// The offset of the asset's name.
    named: usize,
    /// The name.
    pub(crate) name: &'s str,
}

impl Asset<'_> {
    /// The problem of a call for an asset that the theme does not have.
    pub(crate) fn missing(&self) -> Found {
        Found::new(
            ProblemCode::TemplateAssetMissing,
            self.named,
            format!("the theme has no asset `{}`", self.name),
            "check the name: it is the path below `assets/`, such as `css/site.css`",
        )
    }
}

/// The tokens of each output and tag of `items`.
fn inside<'i, 's>(items: &'i [Item<'s>]) -> impl Iterator<Item = &'i [Token<'s>]> {
    items.iter().filter_map(|item| match item {
        Item::Output(delimited) | Item::Tag(delimited) => Some(delimited.tokens.as_slice()),
        Item::Text { .. } => None,
    })
}

/// Each field of the context's `value` that `items` read by its name, with the offset of the value; none
/// if they give a value of that name themselves.
pub(crate) fn fields<'s>(items: &[Item<'s>], value: &str) -> Vec<(usize, &'s str)> {
    if inside(items).any(|tokens| gives(tokens, value)) {
        return Vec::new();
    }
    let places = inside(items).flat_map(|tokens| {
        let before = std::iter::once(None).chain(tokens.iter().map(Some));
        tokens
            .iter()
            .zip(before)
            .zip(1..)
            .map(|((token, before), next)| (token, before, tokens.get(next..).unwrap_or_default()))
    });
    let read = places.filter_map(|(token, before, rest)| {
        let own = before.is_some_and(|before| before.kind == Kind::Op("."));
        let kinds = [0, 1, 2].map(|at| rest.get(at).map(|token| token.kind));
        let field = match kinds {
            [Some(Kind::Op(".")), Some(Kind::Name(field)), _] => Some(field),
            [
                Some(Kind::Op("[")),
                Some(Kind::Text {
                    text,
                    escaped: false,
                }),
                Some(Kind::Op("]")),
            ] => Some(text),
            _ => None,
        };
        let field = field.filter(|_| token.kind == Kind::Name(value) && !own);
        field.map(|field| (token.at, field))
    });
    read.collect()
}

/// Whether an output or a tag of `items` has `word` as a name or as a whole text.
pub(crate) fn names(items: &[Item<'_>], word: &str) -> bool {
    { inside(items).flatten() }.any(|token| match token.kind {
        Kind::Name(name) => name == word,
        Kind::Text { text, .. } => text == word,
        _ => false,
    })
}

/// Whether the tag with `tokens` gives a value the name `value`.
fn gives(tokens: &[Token<'_>], value: &str) -> bool {
    let mut kinds = tokens.iter().map(|token| token.kind);
    let named = |kind| kind == Kind::Name(value);
    match kinds.next() {
        Some(Kind::Name("for")) => kinds
            .take_while(|kind| *kind != Kind::Name("in"))
            .any(named),
        Some(Kind::Name("set")) => kinds.take_while(|kind| *kind != Kind::Op("=")).any(named),
        Some(Kind::Name("with")) => {
            let next = kinds.clone().skip(1);
            { kinds.zip(next) }.any(|(kind, next)| named(kind) && next == Kind::Op("="))
        }
        _ => false,
    }
}

/// Every call of `asset` in `items` that is written as one may be.
pub(crate) fn assets<'s>(items: &[Item<'s>]) -> Vec<Asset<'s>> {
    inside(items)
        .flat_map(|tokens| tokens.iter().enumerate().map(move |(at, _)| (tokens, at)))
        .filter_map(|(tokens, at)| asset(tokens, at))
        .collect()
}

/// The call of `asset` that begins at the token `at`: with one string, and not the name of a field, a
/// filter, or a test.
fn asset<'s>(tokens: &[Token<'s>], at: usize) -> Option<Asset<'s>> {
    let before = at.checked_sub(1).and_then(|before| tokens.get(before));
    let other =
        before.is_some_and(|token| matches!(token.kind, Kind::Op("." | "|") | Kind::Name("is")));
    match tokens.get(at..at.saturating_add(4)) {
        Some(
            [
                Token {
                    kind: Kind::Name("asset"),
                    at,
                    ..
                },
                Token {
                    kind: Kind::Op("("),
                    ..
                },
                Token {
                    kind:
                        Kind::Text {
                            text,
                            escaped: false,
                        },
                    at: named,
                    ..
                },
                Token {
                    kind: Kind::Op(")"),
                    ..
                },
            ],
        ) if !other => Some(Asset {
            at: *at,
            named: *named,
            name: text,
        }),
        _ => None,
    }
}

/// The help of a problem of syntax.
pub(crate) const SYNTAX: &str =
    "see how tags and outputs are written in the documentation of templates";

/// A call that is an output of its own, whose result the engine writes unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Call {
    /// `{{ super() }}`.
    Super,
    /// `{{ loop(…) }}` directly in a recursive loop.
    Loop,
}

/// One part of a template.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node<'s> {
    /// Text.
    Text { text: &'s str, at: usize },
    /// An output, and what it calls when it is one of the calls that write what was escaped before.
    Output {
        delimited: Delimited<'s>,
        call: Option<Call>,
    },
    /// A condition: each branch, and whether one is `else`.
    If {
        at: usize,
        branches: Vec<Vec<Node<'s>>>,
        otherwise: bool,
    },
    /// A loop, whether it may call itself, and what is shown when it has no items.
    For {
        at: usize,
        recursive: bool,
        body: Vec<Node<'s>>,
        otherwise: Option<Vec<Node<'s>>>,
    },
    /// Names for values.
    With { at: usize, body: Vec<Node<'s>> },
    /// A block.
    Block {
        at: usize,
        name: &'s str,
        body: Vec<Node<'s>>,
    },
    /// A partial.
    Include { at: usize, name: String },
    /// The layout.
    Extends { at: usize, name: String },
}

/// The tags that open a part, and the tag that closes it.
const OPENERS: [(&str, &str); 4] = [
    ("if", "endif"),
    ("for", "endfor"),
    ("with", "endwith"),
    ("block", "endblock"),
];

/// Tags that the language does not offer, with the tag that closes each, if any.
const REFUSED: [(&str, &str); 13] = [
    ("macro", "endmacro"),
    ("call", "endcall"),
    ("filter", "endfilter"),
    ("autoescape", "endautoescape"),
    ("import", ""),
    ("from", ""),
    ("do", ""),
    ("break", ""),
    ("continue", ""),
    ("endmacro", ""),
    ("endcall", ""),
    ("endfilter", ""),
    ("endautoescape", ""),
];

/// The names that are words of the language, never values or functions.
const WORDS: [&str; 7] = ["and", "or", "not", "in", "is", "if", "else"];

/// A part being read.
struct Frame<'s> {
    /// The tag that opened it, such as `if`; empty for the template itself.
    tag: &'s str,
    /// The tag that closes a refused part, whose content is skipped.
    skip: &'static str,
    at: usize,
    name: &'s str,
    /// The branches before the current one.
    done: Vec<Vec<Node<'s>>>,
    current: Vec<Node<'s>>,
    otherwise: bool,
    /// Whether it is a recursive loop.
    recursive: bool,
}

impl<'s> Frame<'s> {
    const fn new(tag: &'s str, at: usize) -> Self {
        Self {
            tag,
            skip: "",
            at,
            name: "",
            done: Vec::new(),
            current: Vec::new(),
            otherwise: false,
            recursive: false,
        }
    }

    fn branch(&mut self) {
        self.done.push(std::mem::take(&mut self.current));
    }

    fn close(mut self) -> Node<'s> {
        let at = self.at;
        self.branch();
        let mut branches = self.done;
        match self.tag {
            "if" => Node::If {
                at,
                branches,
                otherwise: self.otherwise,
            },
            "for" => {
                let otherwise = (branches.len() > 1).then(|| branches.pop().unwrap_or_default());
                Node::For {
                    at,
                    recursive: self.recursive,
                    body: branches.into_iter().next().unwrap_or_default(),
                    otherwise,
                }
            }
            "with" => Node::With {
                at,
                body: branches.into_iter().next().unwrap_or_default(),
            },
            _ => Node::Block {
                at,
                name: self.name,
                body: branches.into_iter().next().unwrap_or_default(),
            },
        }
    }
}

/// The tree of `items`, with every problem of the language.
pub(crate) fn parse(items: Vec<Item<'_>>) -> (Vec<Node<'_>>, Vec<Found>) {
    let mut found = Vec::new();
    let mut stack = vec![Frame::new("", 0)];
    let mut seen_tag = false;
    for item in items {
        let skipping = stack.last().is_some_and(|frame| !frame.skip.is_empty());
        match item {
            Item::Text { .. } | Item::Output(_) if skipping => {}
            Item::Text { text, at } => push(&mut stack, Node::Text { text, at }),
            Item::Output(delimited) => {
                let tokens = delimited.tokens.as_slice();
                let again = again(tokens).filter(|_| repeats(&stack));
                let call = if is_super(tokens) {
                    Some(Call::Super)
                } else {
                    let checked = again.unwrap_or(tokens);
                    expression(checked, Use::Output, delimited.start, &mut found);
                    again.map(|_| Call::Loop)
                };
                seen_tag = true;
                push(&mut stack, Node::Output { delimited, call });
            }
            Item::Tag(delimited) => {
                let first = seen_tag;
                seen_tag = true;
                tag(&delimited, &mut stack, &mut found, skipping, first);
            }
        }
    }
    unclosed(&mut stack, 1, &mut found);
    let nodes = stack.pop().map_or_else(Vec::new, |root| root.current);
    (nodes, found)
}

fn push<'s>(stack: &mut [Frame<'s>], node: Node<'s>) {
    stack
        .last_mut()
        .into_iter()
        .zip([node])
        .for_each(|(frame, node)| frame.current.push(node));
}

/// Closes the parts open deeper than `depth`, each of which is not closed, into the one at `depth`.
fn unclosed(stack: &mut Vec<Frame<'_>>, depth: usize, found: &mut Vec<Found>) {
    let open = stack.split_off(depth.min(stack.len()));
    let closed = open.into_iter().rev().fold(None, |child, mut frame| {
        frame.current.extend(child);
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            frame.at,
            format!("`{{% {} %}}` is not closed", frame.tag),
            "close it, for example with `{% end` and its name `%}`",
        ));
        Some(frame.close())
    });
    if let Some(node) = closed {
        push(stack, node);
    }
}

/// What `loop(…)` is called with, if the tokens are that and nothing else.
fn again<'t, 's>(tokens: &'t [Token<'s>]) -> Option<&'t [Token<'s>]> {
    match tokens {
        [
            Token {
                kind: Kind::Name("loop"),
                ..
            },
            Token {
                kind: Kind::Op("("),
                ..
            },
            values @ ..,
            Token {
                kind: Kind::Op(")"),
                ..
            },
        ] if top_level(tokens).count() == 1 => Some(values),
        _ => None,
    }
}

/// Whether what comes now in the `stack` is directly in a recursive loop: in no other loop or block inside
/// it, and not in its `else`.
fn repeats(stack: &[Frame<'_>]) -> bool {
    let mut open = stack.iter().rev();
    let nearest = open.find(|frame| ["for", "block"].contains(&frame.tag));
    nearest.is_some_and(|frame| frame.recursive && !frame.otherwise)
}

/// Whether the tokens are `super()` and nothing else.
fn is_super(tokens: &[Token<'_>]) -> bool {
    matches!(
        tokens
            .iter()
            .map(|token| token.kind)
            .collect::<Vec<_>>()
            .as_slice(),
        [Kind::Name("super"), Kind::Op("("), Kind::Op(")")]
    )
}

/// Reads `{% include %}` or `{% extends %}`.
fn naming<'s>(
    name: &str,
    rest: &[Token<'s>],
    at: usize,
    stack: &mut [Frame<'s>],
    found: &mut Vec<Found>,
    after_tag: bool,
) {
    let Some(target) = literal(rest) else {
        found.push(Found::new(
            ProblemCode::TemplateUnknownTag,
            at,
            format!("`{{% {name} %}}` names its template other than by one string, such as `\"partials/summary\"`"),
            "write the template's name in quotes, without `ignore missing`",
        ));
        return;
    };
    let node = if name == "include" {
        Node::Include {
            at,
            name: target.to_owned(),
        }
    } else {
        if after_tag || stack.len() > 1 {
            found.push(Found::new(
                ProblemCode::TemplateSyntax,
                at,
                "`{% extends %}` is not the first tag of the template",
                "put it first; a template builds on one layout",
            ));
        }
        Node::Extends {
            at,
            name: target.to_owned(),
        }
    };
    push(stack, node);
}

/// Reads one tag.
fn tag<'s>(
    delimited: &Delimited<'s>,
    stack: &mut Vec<Frame<'s>>,
    found: &mut Vec<Found>,
    skipping: bool,
    after_tag: bool,
) {
    let at = delimited.start;
    let tokens = delimited.tokens.as_slice();
    let Some((
        Token {
            kind: Kind::Name(name),
            ..
        },
        rest,
    )) = tokens.split_first()
    else {
        if !skipping {
            found.push(Found::new(
                ProblemCode::TemplateSyntax,
                at,
                "a tag begins with its name",
                "write a tag such as `{% if … %}`",
            ));
        }
        return;
    };
    let name = *name;
    if skipping {
        if stack.last().is_some_and(|frame| frame.skip == name) {
            stack.pop();
        }
        return;
    }
    let syntax =
        |message: String, help: &str| Found::new(ProblemCode::TemplateSyntax, at, message, help);
    match name {
        "if" | "for" | "with" | "block" => {
            if stack.len() > TemplateLimits::NESTING {
                found.push(syntax(
                    format!("tags are nested more than {} deep", TemplateLimits::NESTING),
                    "move part of the template into a partial",
                ));
            }
            let mut frame = Frame::new(name, at);
            match name {
                "if" => expression(rest, Use::Condition, at, found),
                "for" => frame.recursive = for_tag(rest, at, found),
                "with" => assignments(rest, at, found, true),
                _ => frame.name = block_name(rest, at, found),
            }
            stack.push(frame);
        }
        "elif" | "else" => {
            let open = stack.last_mut().filter(|frame| {
                !frame.otherwise && (frame.tag == "if" || (frame.tag == "for" && name == "else"))
            });
            match open {
                Some(frame) => {
                    frame.branch();
                    frame.otherwise = name == "else";
                    if name == "elif" {
                        expression(rest, Use::Condition, at, found);
                    } else if !rest.is_empty() {
                        found.push(syntax(
                            "`{% else %}` has nothing after `else`".to_owned(),
                            "use `{% elif … %}` for another condition",
                        ));
                    }
                }
                None => found.push(syntax(
                    format!("`{{% {name} %}}` belongs to no `{{% if %}}`"),
                    "delete it, or open an `{% if … %}` before it",
                )),
            }
        }
        "endif" | "endfor" | "endwith" | "endblock" => close(name, rest, at, stack, found),
        "include" | "extends" => naming(name, rest, at, stack, found, after_tag),
        "set" => {
            if rest.iter().any(|token| token.kind == Kind::Op("=")) {
                assignments(rest, at, found, false);
            } else {
                found.push(Found::new(
                    ProblemCode::TemplateUnknownTag,
                    at,
                    "`{% set %}` blocks are not offered, as what they keep would be escaped twice or not at all",
                    "give a value a name with `{% set name = value %}`",
                ));
                let mut frame = Frame::new("set", at);
                frame.skip = "endset";
                stack.push(frame);
            }
        }
        _ => refused(name, at, stack, found),
    }
}

fn refused<'s>(name: &'s str, at: usize, stack: &mut Vec<Frame<'s>>, found: &mut Vec<Found>) {
    match REFUSED.iter().find(|(tag, _)| *tag == name) {
        Some((_, end)) => {
            found.push(Found::new(
                ProblemCode::TemplateUnknownTag,
                at,
                format!("`{{% {name} %}}` is not offered in templates"),
                "see the tags that templates have in the documentation of templates",
            ));
            if !end.is_empty() {
                let mut frame = Frame::new(name, at);
                frame.skip = end;
                stack.push(frame);
            }
        }
        None => found.push(Found::new(
            ProblemCode::TemplateUnknownTag,
            at,
            format!("templates have no tag `{name}`"),
            "see the tags that templates have in the documentation of templates",
        )),
    }
}

fn close<'s>(
    name: &str,
    rest: &[Token<'s>],
    at: usize,
    stack: &mut Vec<Frame<'s>>,
    found: &mut Vec<Found>,
) {
    let opener = OPENERS
        .iter()
        .find(|(_, end)| *end == name)
        .map_or("", |(open, _)| *open);
    // A tag that closes an outer one closes those inside it too, each of which is not closed: so one
    // forgotten `{% endif %}` is one problem.
    let open = stack
        .iter()
        .skip(1)
        .rposition(|frame| frame.tag == opener)
        .map(|at| at + 1);
    unclosed(stack, open.map_or(stack.len(), |at| at + 1), found);
    let matches = stack.len() > 1 && stack.last().is_some_and(|frame| frame.tag == opener);
    if !matches {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            format!("`{{% {name} %}}` closes no `{{% {opener} %}}`"),
            "delete it, or check which tags it closes",
        ));
        return;
    }
    let named = match rest {
        [] => true,
        [
            Token {
                kind: Kind::Name(given),
                ..
            },
        ] => stack
            .last()
            .is_some_and(|frame| frame.tag == "block" && frame.name == *given),
        _ => false,
    };
    if !named {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            format!("`{{% {name} %}}` names another part than the one it closes"),
            "write only the name of the block that it closes, or nothing",
        ));
    }
    stack
        .pop()
        .map(Frame::close)
        .into_iter()
        .for_each(|node| push(stack, node));
}

/// The string of `{% include "name" %}`, if that is all there is.
fn literal<'s>(tokens: &[Token<'s>]) -> Option<&'s str> {
    match tokens {
        [
            Token {
                kind:
                    Kind::Text {
                        text,
                        escaped: false,
                    },
                ..
            },
        ] => Some(text),
        _ => None,
    }
}

fn block_name<'s>(tokens: &[Token<'s>], at: usize, found: &mut Vec<Found>) -> &'s str {
    match tokens {
        [
            Token {
                kind: Kind::Name(name),
                ..
            },
        ] if !name.starts_with("__") && !WORDS.contains(name) => name,
        _ => {
            found.push(Found::new(
                ProblemCode::TemplateSyntax,
                at,
                "`{% block %}` has one name, such as `content`",
                "write `{% block content %}`",
            ));
            ""
        }
    }
}

/// `{% for target in values if condition recursive %}`, and whether it is recursive.
fn for_tag(tokens: &[Token<'_>], at: usize, found: &mut Vec<Found>) -> bool {
    let split = top_level(tokens)
        .find(|&(_, token)| token.kind == Kind::Name("in"))
        .map(|(index, _)| index);
    let Some(split) = split else {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            "`{% for %}` is `{% for item in items %}`",
            "name the items after `in`",
        ));
        return false;
    };
    targets(tokens.get(..split).unwrap_or_default(), at, found);
    let rest = tokens.get(split + 1..).unwrap_or_default();
    // After a value, the word can be no value of that name.
    let (rest, recursive) = match rest {
        [
            values @ ..,
            before,
            Token {
                kind: Kind::Name("recursive"),
                ..
            },
        ] if ends_value(Some(before.kind)) => (rest.get(..=values.len()).unwrap_or_default(), true),
        _ => (rest, false),
    };
    let condition = top_level(rest)
        .find(|&(_, token)| token.kind == Kind::Name("if"))
        .map(|(index, _)| index);
    match condition {
        Some(index) => {
            expression(rest.get(..index).unwrap_or_default(), Use::Value, at, found);
            expression(
                rest.get(index + 1..).unwrap_or_default(),
                Use::Condition,
                at,
                found,
            );
        }
        None => expression(rest, Use::Value, at, found),
    }
    recursive
}

/// `name = value, …` of `with` (several, `separated`) and `set` (one, with targets).
fn assignments(tokens: &[Token<'_>], at: usize, found: &mut Vec<Found>, several: bool) {
    let mut parts = Vec::new();
    let mut from = 0;
    if several {
        for (index, token) in top_level(tokens) {
            if token.kind == Kind::Op(",") {
                parts.push(tokens.get(from..index).unwrap_or_default());
                from = index + 1;
            }
        }
    }
    parts.push(tokens.get(from..).unwrap_or_default());
    for part in parts {
        let equals = part.iter().position(|token| token.kind == Kind::Op("="));
        match equals {
            Some(index) if several => match part.get(..index) {
                Some(
                    [
                        Token {
                            kind: Kind::Name(name),
                            ..
                        },
                    ],
                ) if is_free(name) => {}
                _ => found.push(Found::new(
                    ProblemCode::TemplateSyntax,
                    at,
                    "`{% with %}` gives names, as `{% with name = value %}`",
                    "give each name its own plain word, such as `title`",
                )),
            },
            Some(index) => targets(part.get(..index).unwrap_or_default(), at, found),
            None => found.push(Found::new(
                ProblemCode::TemplateSyntax,
                at,
                "a name is given a value with `=`",
                "write `name = value`, such as `{% with title = post.title %}`",
            )),
        }
        // Without `=`, there is no value to check: the problem above is the only one.
        if let Some(index) = equals {
            let value = part.get(index + 1..).unwrap_or_default();
            expression(value, Use::Value, at, found);
        }
    }
}

/// The names a loop or `set` gives: `name` or `a, b`.
fn targets(tokens: &[Token<'_>], at: usize, found: &mut Vec<Found>) {
    let valid = !tokens.is_empty()
        && tokens
            .iter()
            .enumerate()
            .all(|(index, token)| match token.kind {
                Kind::Name(name) => index % 2 == 0 && is_free(name),
                Kind::Op(",") => index % 2 == 1 && index + 1 < tokens.len(),
                _ => false,
            });
    if !valid {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            "values are given names such as `item`, or `key, value`",
            "write one name, or names separated by commas",
        ));
    }
}

/// Whether a name can be given to a value.
fn is_free(name: &str) -> bool {
    !name.starts_with("__")
        && !WORDS.contains(&name)
        && !["loop", "true", "false", "none", "super", "range", "asset"].contains(&name)
}

/// The tokens with their indexes, without those inside brackets.
fn top_level<'t, 's>(tokens: &'t [Token<'s>]) -> impl Iterator<Item = (usize, &'t Token<'s>)> {
    let mut depth = 0_i64;
    tokens.iter().enumerate().filter(move |(_, token)| {
        let before = depth;
        match token.kind {
            Kind::Op("(" | "[" | "{") => depth += 1,
            Kind::Op(")" | "]" | "}") => depth -= 1,
            _ => {}
        }
        before == 0 && depth == 0
    })
}

/// Where an expression is used.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Use {
    Output,
    Condition,
    Value,
}

/// Checks an expression against the rules of the language.
fn expression(tokens: &[Token<'_>], used: Use, at: usize, found: &mut Vec<Found>) {
    if tokens.is_empty() {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            "a value is missing",
            "write a value, such as `post.title`",
        ));
        return;
    }
    if used != Use::Value && top_level(tokens).any(|(_, token)| token.kind == Kind::Op(",")) {
        found.push(Found::new(
            ProblemCode::TemplateSyntax,
            at,
            "an output or condition has one value",
            "write one value, or a list such as `[a, b]`",
        ));
    }
    for (token, next) in tokens
        .iter()
        .zip(tokens.iter().skip(1).map(Some).chain([None]))
    {
        if let Some(operator) = unfinished(token.kind, next.map(|next| next.kind)) {
            found.push(Found::new(
                ProblemCode::TemplateSyntax,
                token.at,
                format!("a value is missing after `{operator}`"),
                "write a value, such as `post.title`",
            ));
        }
    }
    let mut brackets: Vec<&str> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let before = index
            .checked_sub(1)
            .and_then(|before| tokens.get(before))
            .map(|token| token.kind);
        let rule = rule(tokens, index, token.kind, before, &brackets);
        if let Some((code, message, help)) = rule {
            found.push(Found::new(code, token.at, message, help));
        }
        match token.kind {
            Kind::Op("(") if follows(tokens, index, &[Kind::Op("|"), Kind::Name("picture")]) => {
                brackets.push(PICTURE);
            }
            Kind::Op(open @ ("(" | "[" | "{")) => brackets.push(open),
            Kind::Op(")" | "]" | "}") => {
                brackets.pop();
            }
            _ => {}
        }
    }
}

/// The operator `kind`, if it needs a value after it and `next` is none, or ends a bracket that it
/// does not leave empty.
fn unfinished<'s>(kind: Kind<'s>, next: Option<Kind<'s>>) -> Option<&'s str> {
    let operator = match kind {
        Kind::Op(
            operator @ ("." | "|" | "~" | "==" | "!=" | "<" | ">" | "<=" | ">=" | "-" | ":" | "("
            | "[" | ","),
        ) => operator,
        Kind::Name(word @ ("is" | "not" | "and" | "or" | "in")) => word,
        _ => return None,
    };
    let closes = matches!(next, Some(Kind::Op(")" | "]" | "}")));
    let left = next.is_none() || (closes && !matches!(operator, "," | "(" | "["));
    left.then_some(operator)
}

/// The bracket of the arguments of the filter `picture`, the only one whose arguments have names.
const PICTURE: &str = "|picture(";

/// Whether the tokens just before `index` are `kinds`.
fn follows(tokens: &[Token<'_>], index: usize, kinds: &[Kind<'_>]) -> bool {
    let before = tokens.get(..index).unwrap_or_default().iter();
    before
        .map(|token| token.kind)
        .rev()
        .take(kinds.len())
        .eq(kinds.iter().rev().copied())
}

type Rule = Option<(ProblemCode, String, &'static str)>;

/// The problem of one token of an expression, if any.
fn rule(
    tokens: &[Token<'_>],
    index: usize,
    kind: Kind<'_>,
    before: Option<Kind<'_>>,
    brackets: &[&str],
) -> Rule {
    let unknown = |message: String, help| Some((ProblemCode::TemplateUnknownTag, message, help));
    match kind {
        Kind::Name(name) if name.starts_with("__") => unknown(
            format!("`{name}`: names that begin with `__` are kept for WhisperCMS"),
            "choose another name",
        ),
        Kind::Name(name) if before == Some(Kind::Op("|")) => filter(name),
        Kind::Name(name)
            if matches!(before, Some(Kind::Name("is")))
                || (before == Some(Kind::Name("not"))
                    && index >= 2
                    && tokens.get(index - 2).map(|token| token.kind) == Some(Kind::Name("is"))) =>
        {
            if name == "not" || TESTS.iter().any(|test| test.name == name) {
                None
            } else {
                unknown(
                    format!("templates have no test `{name}`"),
                    "see the tests that templates have in the documentation of templates",
                )
            }
        }
        Kind::Name(name @ ("if" | "else")) => unknown(
            format!("`{name}` inside a value is not offered"),
            "use `{% if … %}` around the output",
        ),
        Kind::Op("(") => call(tokens, index, before),
        Kind::Op("+" | "*" | "/" | "//" | "%" | "**") => unknown(
            "arithmetic is not offered in templates".to_owned(),
            "give the template the value it needs",
        ),
        Kind::Op("-") if ends_value(before) => unknown(
            "arithmetic is not offered in templates".to_owned(),
            "give the template the value it needs",
        ),
        Kind::Op(":") if brackets.last() == Some(&"[") => unknown(
            "slices are not offered in templates".to_owned(),
            "use `first`, `last`, or `truncate`",
        ),
        Kind::Op("=") if brackets.last() == Some(&PICTURE) => {
            let named = |name: &&str| {
                let name = Kind::Name(name);
                follows(tokens, index, &[Kind::Op("("), name])
                    || follows(tokens, index, &[Kind::Op(","), name])
            };
            if ["sizes", "class", "loading"].iter().any(named) {
                None
            } else {
                unknown(
                    "`picture` has no such argument".to_owned(),
                    "it has `sizes`, `class`, and `loading`, as in `{{ item.picture|picture(class=\"wide\") }}`",
                )
            }
        }
        Kind::Op("=") => unknown(
            "named arguments are not offered in templates".to_owned(),
            "give arguments in order",
        ),
        Kind::Name(_) | Kind::Text { .. } | Kind::Number | Kind::Op("{")
            if ends_value(before) && (ends_value(Some(kind)) || kind == Kind::Op("{")) =>
        {
            Some((
                ProblemCode::TemplateSyntax,
                "two values follow each other with nothing between them".to_owned(),
                "join text with `~`, or write a filter with `|`",
            ))
        }
        _ => None,
    }
}

/// The problem of the filter `name`, if any.
fn filter(name: &str) -> Rule {
    if FILTERS.iter().any(|filter| filter.name == name) {
        None
    } else if name == "safe" {
        Some((
            ProblemCode::TemplateUnsafeOutput,
            "`safe` is not offered: every output is escaped for its place".to_owned(),
            "delete `|safe`; HTML that WhisperCMS cleaned, such as a post's content, is output as it is",
        ))
    } else {
        Some((
            ProblemCode::TemplateUnknownTag,
            format!("templates have no filter `{name}`"),
            "see the filters that templates have in the documentation of templates",
        ))
    }
}

/// Whether the filter `css` is the last of an output.
pub(crate) fn ends_in_css(tokens: &[Token<'_>]) -> bool {
    let kinds: Vec<_> = tokens
        .iter()
        .rev()
        .take(2)
        .map(|token| token.kind)
        .collect();
    kinds == [Kind::Name("css"), Kind::Op("|")]
}

/// Whether a token before `-` ends a value, so that `-` subtracts.
fn ends_value(before: Option<Kind<'_>>) -> bool {
    match before {
        Some(Kind::Name(name)) => !WORDS.contains(&name),
        Some(Kind::Text { .. } | Kind::Number | Kind::Op(")" | "]" | "}")) => true,
        _ => false,
    }
}

/// The problem of `(` at `index`, if it calls something that templates may not call.
fn call(tokens: &[Token<'_>], index: usize, before: Option<Kind<'_>>) -> Rule {
    let unknown =
        |message: &str, help| Some((ProblemCode::TemplateUnknownTag, message.to_owned(), help));
    let two = index
        .checked_sub(2)
        .and_then(|at| tokens.get(at))
        .map(|token| token.kind);
    let three = index
        .checked_sub(3)
        .and_then(|at| tokens.get(at))
        .map(|token| token.kind);
    match before {
        Some(Kind::Name(name)) if WORDS.contains(&name) => None,
        Some(Kind::Name(_)) if two == Some(Kind::Op("|")) => None,
        Some(Kind::Name(_))
            if two == Some(Kind::Name("is"))
                || (two == Some(Kind::Name("not")) && three == Some(Kind::Name("is"))) =>
        {
            None
        }
        Some(Kind::Name("cycle"))
            if two == Some(Kind::Op(".")) && three == Some(Kind::Name("loop")) =>
        {
            None
        }
        Some(Kind::Name(_)) if two == Some(Kind::Op(".")) => unknown(
            "method calls are not offered in templates",
            "use a filter, such as `items` for the fields of a value",
        ),
        Some(Kind::Name("range")) => None,
        Some(Kind::Name("asset")) => match index.checked_sub(1).and_then(|at| asset(tokens, at)) {
            Some(_) => None,
            None => unknown(
                "`asset(…)` names its asset other than by one string, such as `\"css/site.css\"`",
                "write the asset's path below `assets/` in quotes",
            ),
        },
        Some(Kind::Name("super")) => unknown(
            "`super()` is used alone, as `{{ super() }}`",
            "write `{{ super() }}` where the layout's content goes",
        ),
        Some(Kind::Name("loop")) => unknown(
            "`loop(…)` is used alone, directly in a loop that is `recursive`",
            "write `{{ loop(item.below) }}` in `{% for item in items recursive %}`, and in no other loop or \
             block inside it",
        ),
        Some(Kind::Name(name)) if name.starts_with("__") => None,
        Some(Kind::Name(_)) => unknown(
            "templates call only `asset(…)`, `range(…)`, `super()`, `loop(…)`, and `loop.cycle(…)`",
            "use a filter, or give the template the value it needs",
        ),
        Some(Kind::Text { .. } | Kind::Number | Kind::Op(")" | "]" | "}")) => unknown(
            "only names can be called",
            "use a filter, or give the template the value it needs",
        ),
        _ => None,
    }
}
