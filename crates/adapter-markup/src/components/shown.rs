//! The forms of components and the bodies of patterns, in their places
//! (specs/036-content-components research R3, R4, R7, and R10).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use application::markup::{
    Bound, Excess, LinkAnswer, MarkupRules, Rendered, Source, UseFault, UseProblem, Used,
};
use domain::component::{
    Component, ComponentTag, Components, Found, Piece, ValueFault, ValueProblem, Values,
};
use domain::configuration::TimeZoneName;
use domain::content::PatternName;
use domain::html::{AddressUse, PermittedHtml, RenderedContent};
use domain::setting::SettingType;
use domain::template::Value;

use super::pairs::{Fate, Paired, is_something, paired};
use super::places::{Side, marks, take};
use super::{Document, Kind, Tag, is_place, number};
use crate::tags::{Token, write};
use crate::{finish, limits, markdown, sanitize};

/// The HTML of `document`, which is the body `body` with its components paired and is within the limits, on a site
/// with `components` and `rules`.
pub(crate) fn render(
    body: &str,
    document: &Paired,
    rules: MarkupRules<'_>,
    (components, zone): (&Components, &TimeZoneName),
    source: &mut impl Source,
) -> Rendered {
    let mut show = Show {
        rules,
        components,
        zone,
        source,
        patterns: BTreeMap::new(),
        way: Vec::new(),
        without: false,
        top: 0,
        deep: 0,
        uses: 0,
        bytes: 0,
        brought: 0,
        told: BTreeSet::new(),
        problems: Vec::new(),
        shown: Vec::new(),
        out: Vec::new(),
    };
    // Whatever this ends with, the patterns that show themselves are told of inside.
    let _ = show.document(document);
    let mut problems = std::mem::take(&mut show.problems);
    let (tokens, shown) = (
        std::mem::take(&mut show.out),
        std::mem::take(&mut show.shown),
    );
    let content = match finished(tokens, shown, rules.html) {
        Ok(content) => content,
        Err(excess) => {
            show.without = true;
            let _ = show.document(document);
            let first = document.fates.iter().position(|fate| *fate == Fate::Whole);
            problems.push((
                first.unwrap_or_default(),
                UseFault::Bound(Bound::Body(excess)),
            ));
            // What stands between the tags is within the limits, as it was looked at before.
            finished(std::mem::take(&mut show.out), Vec::new(), rules.html).unwrap_or_default()
        }
    };
    problems.sort_by_key(|(tag, _)| *tag);
    Rendered {
        content,
        problems: at_their_places(body, problems, &document.tags),
    }
}

/// The limit that `document` is over without its components.
pub(crate) fn excess(document: &Document, permitted: &PermittedHtml) -> Result<(), Excess> {
    let tokens: Vec<_> = { document.tokens.iter() }
        .filter(|token| !is_place(token))
        .cloned()
        .collect();
    limits::check(&write(&tokens), &tokens, permitted)
}

/// `tokens` as final HTML, with the components `shown` by their numbers.
fn finished(
    mut tokens: Vec<Token>,
    shown: Vec<(ComponentTag, Values)>,
    permitted: &PermittedHtml,
) -> Result<RenderedContent, Excess> {
    finish::anchors(&mut tokens);
    if !shown.is_empty() {
        limits::check(&write(&tokens), &tokens, permitted)?;
        let (html, outline) = sanitize::sanitize_marked(&tokens, permitted);
        if let Some((html, uses)) = take(&html, &tokens, shown) {
            return Ok(RenderedContent {
                html,
                outline,
                uses,
            });
        }
        // HTML that a browser reads in another order than it is written: nobody can say where a component is.
        tokens.retain(|token| !is_place(token));
    }
    let (html, outline) = sanitize::sanitize(&tokens, permitted);
    Ok(RenderedContent {
        html,
        outline,
        uses: Vec::new(),
    })
}

/// `problems`, each with the number of its tag among `tags`, in order, with their places in `body`.
fn at_their_places(body: &str, problems: Vec<(usize, UseFault)>, tags: &[Tag]) -> Vec<UseProblem> {
    let mut places = markdown::Places::of(body);
    let mut wrong: Vec<_> = { problems.into_iter() }
        .filter_map(|(number, fault)| tags.get(number).map(|tag| (tag, fault)))
        .collect();
    wrong.sort_by_key(|(tag, _)| tag.at);
    { wrong.into_iter() }
        .map(|(tag, fault)| UseProblem {
            used: tag.used.clone(),
            position: places.at(tag.at),
            fault,
        })
        .collect()
}

/// A pattern shows itself: its name, and the names from it to the one that does.
struct Looped(Vec<PatternName>);

/// Shows the components and patterns of a body.
struct Show<'a, S> {
    rules: MarkupRules<'a>,
    components: &'a Components,
    zone: &'a TimeZoneName,
    source: &'a mut S,
    /// The patterns that were read.
    patterns: BTreeMap<PatternName, Option<Rc<Paired>>>,
    /// The patterns that this is in, the outermost first.
    way: Vec<PatternName>,
    /// Whether only what stands between tags is shown.
    without: bool,
    /// The number of the last tag in the body itself.
    top: usize,
    /// How many components this is in.
    deep: usize,
    uses: usize,
    bytes: usize,
    /// How many patterns were shown.
    brought: usize,
    /// The bounds of which it is told that this body is beyond them.
    told: BTreeSet<String>,
    problems: Vec<(usize, UseFault)>,
    shown: Vec<(ComponentTag, Values)>,
    out: Vec<Token>,
}

/// What follows the inside of a component that is shown.
struct After {
    number: usize,
    tokens: Vec<Token>,
}

impl<S: Source> Show<'_, S> {
    /// Adds `document` to what is shown: the body, or the last pattern of the way.
    fn document(&mut self, document: &Paired) -> Result<(), Looped> {
        let mut open: Vec<Option<After>> = Vec::new();
        // Where the paragraph began that this is in, and whether it has the tag of a component.
        let mut paragraph: Option<(usize, bool)> = None;
        // A tag among the words for an image has no mark, and is told of here.
        for (at, tag) in document.tags.iter().enumerate() {
            if tag.in_words && tag.kind != Kind::Close && !self.is_missing(&tag.used) {
                self.wrong(at, UseFault::InText);
            }
        }
        for (at, token) in document.tokens.iter().enumerate() {
            let marked = number(token).and_then(|number| {
                { document.tags.get(number).zip(document.fates.get(number)) }
                    .map(|(tag, fate)| (number, tag, fate))
            });
            let Some((number, tag, fate)) = marked else {
                match token {
                    Token::Open(name, _) if name == "p" => {
                        paragraph = Some((self.out.len(), false));
                    }
                    Token::Close(name) if name == "p" => {
                        let empty = paragraph.take().filter(|(_, tagged)| *tagged);
                        let empty = empty.filter(|(start, _)| self.is_empty(start + 1));
                        if let Some((start, _)) = empty {
                            self.out.truncate(start);
                            continue;
                        }
                    }
                    _ => {}
                }
                self.element(token.clone());
                continue;
            };
            if let Some((_, tagged)) = &mut paragraph {
                *tagged = true;
            }
            if self.way.is_empty() {
                self.top = number;
            }
            if tag.kind == Kind::Close {
                if let Some(Some(after)) = open.pop() {
                    self.end(after);
                }
                continue;
            }
            let after = if let Fate::Wrong(Some(fault)) = fate {
                self.wrong(number, fault.clone());
                if *fault == UseFault::Unclosed {
                    continue;
                }
                None
            } else {
                let rest = document.tokens.get(at + 1..).unwrap_or_default();
                let has_inside = tag.kind == Kind::Open && !ends_empty(rest);
                self.begin(number, tag, has_inside)?
            };
            match (tag.kind, after) {
                (Kind::Open, after) => open.push(after),
                (_, Some(after)) => self.end(after),
                (_, None) => {}
            }
        }
        for (number, fate) in document.fates.iter().enumerate() {
            if *fate == Fate::Wrong(Some(UseFault::Unopened)) {
                self.wrong(number, UseFault::Unopened);
            }
        }
        Ok(())
    }

    /// Whether `used` is a component of a plugin that the site does not have, which is no mistake.
    fn is_missing(&self, used: &Used) -> bool {
        matches!(used, Used::Component(tag) if self.components.find(tag) == Found::Missing)
    }

    /// Whether nothing was shown since `start`.
    fn is_empty(&self, start: usize) -> bool {
        let shown = self.out.get(start..).unwrap_or_default();
        shown.iter().all(|token| match token {
            Token::Text(text) => text.trim().is_empty(),
            _ => false,
        })
    }

    /// Tells that the tag `number` of the body itself is wrong. A mistake in a pattern is told of with the pattern.
    fn wrong(&mut self, number: usize, fault: UseFault) {
        if self.way.is_empty() && !self.without {
            self.problems.push((number, fault));
        }
    }

    /// Tells once that the body is beyond `bound`, at the tag in it that brings that.
    fn beyond(&mut self, bound: Bound) {
        if !self.without && self.told.insert(bound.to_string()) {
            self.problems.push((self.top, UseFault::Bound(bound)));
        }
    }

    /// Shows `token` of an element or a text, with its address answered.
    fn element(&mut self, token: Token) {
        let mut answers = finish::Answers {
            document: self.way.last(),
            source: &mut *self.source,
        };
        let led = finish::led(token, self.rules.html, &mut answers);
        // Each time a pattern is shown, its notes are others.
        let brought = self.brought;
        let is_own = self.way.is_empty();
        self.out.extend(led.map(|token| match token {
            Token::Open(name, attributes) if !is_own => {
                Token::Open(name, notes_apart(attributes, brought))
            }
            other => other,
        }));
    }

    /// Shows the beginning of the use `tag`, the tag `number`; `has_inside` says that something is between its tags.
    /// Gives what follows the inside; `None` if only that is shown.
    fn begin(
        &mut self,
        number: usize,
        tag: &Tag,
        has_inside: bool,
    ) -> Result<Option<After>, Looped> {
        match &tag.used {
            Used::Component(name) => Ok(self.component(number, name, tag, has_inside)),
            Used::Pattern(name) => {
                let name = name.clone();
                self.pattern(number, name, tag, has_inside).map(|()| None)
            }
        }
    }

    /// Whether one more use is within the bounds.
    fn counts(&mut self) -> bool {
        if self.uses >= Bound::USES {
            self.beyond(Bound::Uses);
            return false;
        }
        self.uses += 1;
        true
    }

    /// Whether `tokens` fit in what can be added.
    fn fits(&mut self, tokens: &[Token]) -> bool {
        let added: usize = tokens.iter().map(size).sum();
        if self.bytes + added > Bound::BYTES {
            self.beyond(Bound::Bytes);
            return false;
        }
        self.bytes += added;
        true
    }

    /// Shows the component `name` up to its inside.
    fn component(
        &mut self,
        number: usize,
        name: &ComponentTag,
        tag: &Tag,
        has_inside: bool,
    ) -> Option<After> {
        let components = self.components;
        let component = match components.find(name) {
            Found::Component(_, component) => component,
            Found::Taken(_) => {
                self.wrong(number, UseFault::Taken);
                return None;
            }
            Found::Unknown(_) => {
                self.wrong(number, UseFault::Unknown);
                return None;
            }
            // The site has no such plugin at the moment, which is not a mistake of the author.
            Found::Missing => return None,
        };
        let values = match component.read(&tag.attributes) {
            Ok(values) => values,
            Err(problems) => {
                for problem in problems {
                    self.wrong(number, UseFault::Value(problem));
                }
                return None;
            }
        };
        if has_inside && !component.has_inside() {
            self.wrong(number, UseFault::Inside);
            return None;
        }
        if self.without {
            return None;
        }
        if self.deep >= Bound::COMPONENTS {
            self.beyond(Bound::Components);
            return None;
        }
        let (values, pictures) = match self.led(component, values) {
            Ok(led) => led,
            Err(problem) => {
                self.wrong(number, UseFault::Value(problem));
                return None;
            }
        };
        let (before, after) = form(component, &values, self.zone);
        let before = self.measured(before, &pictures);
        let after = after.map(|after| self.measured(after, &pictures));
        let all = [before.as_slice(), after.as_deref().unwrap_or_default()].concat();
        if !self.counts() || !self.fits(&all) {
            return None;
        }
        let place = self.shown.len();
        self.shown.push((name.clone(), values));
        self.deep += 1;
        self.out.extend(marks(place, Side::Start));
        self.out.extend(before);
        if after.is_some() {
            self.out.extend(marks(place, Side::Inside));
        }
        let mut tokens: Vec<_> = after
            .is_some()
            .then(|| marks(place, Side::Outside))
            .into_iter()
            .flatten()
            .collect();
        tokens.extend(after.unwrap_or_default());
        tokens.extend(marks(place, Side::End));
        Some(After {
            number: place,
            tokens,
        })
    }

    /// Shows what follows the inside of a component.
    fn end(&mut self, after: After) {
        debug_assert!(after.number < self.shown.len(), "it began");
        self.out.extend(after.tokens);
        self.deep -= 1;
    }

    /// `tokens` of a form with what is known of each of `pictures`, which are the values that lead to media: the
    /// address of each, and how it was written.
    fn measured(&mut self, tokens: Vec<Token>, pictures: &[(String, String)]) -> Vec<Token> {
        let mut answers = finish::Answers {
            document: self.way.last(),
            source: &mut *self.source,
        };
        let one = |token| match token {
            Token::Open(name, attributes) if name == "img" => {
                let shown = finish::value(&attributes, "src");
                let written = pictures.iter().find(|(to, _)| Some(to.as_str()) == shown);
                let attributes = match written {
                    Some((_, written)) => answers.measured(attributes, written),
                    None => attributes,
                };
                Token::Open(name, attributes)
            }
            other => other,
        };
        tokens.into_iter().map(one).collect()
    }

    /// `values` of a use of `component` with every address as it leads now, without those that lead nowhere; and the
    /// address of each medium among them, with how it was written.
    fn led(
        &mut self,
        component: &Component,
        mut values: Values,
    ) -> Result<(Values, Vec<(String, String)>), ValueProblem> {
        let mut pictures = Vec::new();
        for value in component.values() {
            let used = match value.of() {
                SettingType::Address => Some(AddressUse::Link),
                SettingType::Media => Some(AddressUse::Load),
                _ => None,
            };
            let name = value.name().as_str();
            let written = values.get(name).and_then(Value::written);
            let Some((written, used)) = written.map(str::to_owned).zip(used) else {
                continue;
            };
            match self.source.address(self.way.last(), &written, used) {
                LinkAnswer::Leads(to) => {
                    values.insert(name.to_owned(), Value::text(&to));
                    if used == AddressUse::Load {
                        pictures.push((to, written));
                    }
                }
                LinkAnswer::Nowhere => {
                    values.remove(name);
                }
                LinkAnswer::Refused(reason) => {
                    return Err(ValueProblem {
                        name: name.to_owned(),
                        fault: ValueFault::Refused(reason),
                    });
                }
            }
        }
        Ok((values, pictures))
    }

    /// Shows the pattern `name`.
    fn pattern(
        &mut self,
        number: usize,
        name: Option<PatternName>,
        tag: &Tag,
        has_inside: bool,
    ) -> Result<(), Looped> {
        let mut wrong = Vec::new();
        for (at, (attribute, _)) in tag.attributes.iter().enumerate() {
            let fault = if attribute != "name" {
                ValueFault::Unknown
            } else if tag
                .attributes
                .iter()
                .take(at)
                .any(|(other, _)| other == "name")
            {
                ValueFault::Twice
            } else {
                continue;
            };
            let name = attribute.clone();
            wrong.push(UseFault::Value(ValueProblem { name, fault }));
        }
        if has_inside {
            wrong.push(UseFault::Inside);
        }
        let document = name.as_ref().and_then(|name| self.read(name));
        let (Some(name), Some(document)) = (name, document) else {
            wrong.push(UseFault::NoPattern);
            for fault in wrong {
                self.wrong(number, fault);
            }
            return Ok(());
        };
        if !wrong.is_empty() {
            for fault in wrong {
                self.wrong(number, fault);
            }
            return Ok(());
        }
        if self.without {
            return Ok(());
        }
        if let Some(at) = self.way.iter().position(|one| *one == name) {
            let mut way = self.way.get(at..).unwrap_or_default().to_vec();
            way.push(name);
            return Err(Looped(way));
        }
        if self.way.len() >= Bound::PATTERNS {
            self.beyond(Bound::Patterns);
            return Ok(());
        }
        if !self.counts() || !self.fits(&document.tokens) {
            return Ok(());
        }
        let before = (self.out.len(), self.shown.len(), self.deep);
        self.brought += 1;
        self.way.push(name.clone());
        let shown = self.document(&document);
        self.way.pop();
        if let Err(looped) = shown {
            self.out.truncate(before.0);
            self.shown.truncate(before.1);
            self.deep = before.2;
            // The pattern that shows itself is left out, and not those around it.
            if looped.0.first() != Some(&name) {
                return Err(looped);
            }
            self.wrong(number, UseFault::Loop(looped.0));
        }
        Ok(())
    }

    /// The pattern `name`, read once. One that is over a limit of bodies is as one that is not there.
    fn read(&mut self, name: &PatternName) -> Option<Rc<Paired>> {
        if let Some(read) = self.patterns.get(name) {
            return read.clone();
        }
        let body = self.source.pattern(name);
        let document = body.and_then(|body| markdown::convert(&body, true).ok());
        let document = document.filter(|document| excess(document, self.rules.html).is_ok());
        let document = document.map(|document| Rc::new(paired(document, self.components)));
        self.patterns.insert(name.clone(), document.clone());
        document
    }
}

/// Whether nothing is shown from the beginning of `tokens` to the end of the component around them.
fn ends_empty(tokens: &[Token]) -> bool {
    let first = tokens.iter().find(|token| is_something(token));
    // Another tag of a component is something, but for the end that belongs to this one.
    let until = tokens.iter().position(|token| number(token).is_some());
    let ends = until.and_then(|until| tokens.get(until));
    first.is_some_and(|first| ends.is_some_and(|end| std::ptr::eq(first, end)))
}

/// The bytes that `token` adds.
fn size(token: &Token) -> usize {
    match token {
        Token::Text(text) => text.len(),
        Token::Close(name) => name.len() + 3,
        Token::Open(name, attributes) => {
            let attributes = attributes
                .iter()
                .map(|(name, value)| name.len() + value.len() + 4);
            name.len() + 2 + attributes.sum::<usize>()
        }
    }
}

/// The form of `component` with `values`, before its inside and after it; the second is `None` if it has none.
fn form(
    component: &Component,
    values: &Values,
    zone: &TimeZoneName,
) -> (Vec<Token>, Option<Vec<Token>>) {
    let mut before = Vec::new();
    let mut after = None;
    for piece in component.form().show(values, zone) {
        let token = match piece {
            Piece::Inside => {
                after = Some(Vec::new());
                continue;
            }
            Piece::Open(name, attributes) => {
                let attributes = attributes.into_iter();
                let attributes =
                    attributes.map(|(name, value)| (name.to_owned(), value.into_owned()));
                Token::Open(name.to_owned(), attributes.collect())
            }
            Piece::Close(name) => Token::Close(name.to_owned()),
            Piece::Text(text) => Token::Text(text.into_owned()),
        };
        after.as_mut().unwrap_or(&mut before).push(token);
    }
    (before, after)
}

/// `attributes` of an element of the pattern that is the `brought`th to be shown, with the identifiers of its
/// footnotes, and the addresses of these, apart from those of the body and of other patterns.
fn notes_apart(attributes: Vec<(String, String)>, brought: usize) -> Vec<(String, String)> {
    let apart = |(name, value): (String, String)| {
        let start = if name == "href" { "#" } else { "" };
        let note = { ["fnref-", "fn-"].iter() }
            .filter(|_| matches!(name.as_str(), "href" | "id"))
            .find_map(|kind| Some((kind, value.strip_prefix(start)?.strip_prefix(kind)?)));
        let changed = note.map(|(kind, note)| format!("{start}{kind}{brought}-{note}"));
        (name, changed.unwrap_or(value))
    };
    attributes.into_iter().map(apart).collect()
}
