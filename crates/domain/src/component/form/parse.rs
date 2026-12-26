//! Builds the tree of a form from its pieces, and tells everything that is wrong with it.

use std::collections::BTreeSet;

use super::check::{Rules, is_void};
use super::read::{Attribute, Fault, Read, read};
use super::{Condition, Form, FormFault, FormProblem, Node, Text};
use crate::component::ComponentValue;
use crate::component::value::INSIDE;
use crate::html::PermittedHtml;

/// The form `text`, or every problem of it, as [`Form::parse`] says.
pub(super) fn parse(
    text: &str,
    values: &[ComponentValue],
    inside: bool,
    inline: bool,
) -> Result<Vec<Node>, Vec<FormProblem>> {
    let whole = |fault| {
        vec![FormProblem {
            line: 1,
            column: 1,
            fault,
        }]
    };
    if text.len() > Form::MAX_BYTES {
        return Err(whole(FormFault::TooLong));
    } else if text.trim().is_empty() {
        return Err(whole(FormFault::Empty));
    }
    let mut faults = Vec::new();
    let pieces = read(text, &mut faults);
    let rules = Rules {
        values,
        permitted: PermittedHtml::built_in(),
        inline,
    };
    let mut tree = Tree {
        rules,
        inside,
        faults,
        used: BTreeSet::new(),
        last: 0,
        open: Vec::new(),
        nodes: Vec::new(),
    };
    let is_whole = pieces
        .into_iter()
        .all(|(at, piece)| tree.add(at, piece).is_some());
    if is_whole {
        tree.end();
    }
    let mut faults = tree.faults;
    if faults.is_empty() {
        return Ok(tree.nodes);
    }
    faults.sort_by_key(|(at, _)| *at);
    let faults = faults.into_iter();
    Err(faults.map(|(at, fault)| placed(text, at, fault)).collect())
}

/// The problem `fault` at the byte `at` of `text`.
fn placed(text: &str, at: usize, fault: FormFault) -> FormProblem {
    let before = text.get(..at).unwrap_or_default();
    let line = before.rsplit('\n').next().unwrap_or_default();
    FormProblem {
        line: before.matches('\n').count() + 1,
        column: line.chars().count() + 1,
        fault,
    }
}

/// Something that is open.
struct Open {
    /// Where it begins.
    at: usize,
    kind: Kind,
    /// What is in it so far; for a condition, in its present way.
    nodes: Vec<Node>,
}

/// What is open.
enum Kind {
    Element(String, Vec<(String, Vec<Text>)>),
    /// A condition: the ways that are complete, and the condition of the present one, `None` after `else`.
    Choice(Vec<(Option<Condition>, Vec<Node>)>, Option<Condition>),
}

/// What a part of a condition does with it.
enum Next {
    /// Begins another way, with its condition or for every other case.
    Way(Option<Condition>),
    End,
}

/// A form while it is read.
struct Tree<'a> {
    rules: Rules<'a>,
    inside: bool,
    faults: Vec<Fault>,
    /// The values that were used.
    used: BTreeSet<String>,
    /// Where the last inside is.
    last: usize,
    open: Vec<Open>,
    nodes: Vec<Node>,
}

impl<'a> Tree<'a> {
    /// Adds `piece`, which begins at `at`; `None` if nothing after it can be judged.
    fn add(&mut self, at: usize, piece: Read) -> Option<()> {
        match piece {
            Read::Written(text) => {
                if !text.trim().is_empty() {
                    self.check(at, Rules::text);
                }
                self.push(Node::Text(Text::Written(text)));
            }
            Read::Value(name, None) if name == INSIDE => {
                if self.inside {
                    self.check(at, Rules::inside);
                } else {
                    self.faults.push((at, FormFault::NoInside));
                }
                self.last = at;
                self.push(Node::Inside);
            }
            Read::Value(name, date) => {
                self.check(at, Rules::text);
                let shown = self.rules.shown(&name, date.as_deref());
                self.faults.extend(shown.err().map(|fault| (at, fault)));
                self.used.insert(name.clone());
                self.push(Node::Text(Text::Value(name, date)));
            }
            Read::Open(name, attributes) => return self.element(at, name, attributes),
            Read::Close(name) => self.close(at, name),
            Read::If(condition) => {
                self.condition(at, &condition);
                return self.enter(at, Kind::Choice(Vec::new(), Some(condition)));
            }
            Read::Else(condition) => {
                if let Some(condition) = &condition {
                    self.condition(at, condition);
                }
                self.way(at, Next::Way(condition));
            }
            Read::EndIf => self.way(at, Next::End),
        }
        Some(())
    }

    /// Adds what `check` finds wrong with something at `at`, given the elements around it, the innermost first.
    fn check(&mut self, at: usize, check: impl FnOnce(&Rules<'a>, &[&str]) -> Option<FormFault>) {
        let around = self.open.iter().rev().filter_map(|open| match &open.kind {
            Kind::Element(name, _) => Some(name.as_str()),
            Kind::Choice(..) => None,
        });
        let around: Vec<&str> = around.collect();
        let fault = check(&self.rules, &around);
        self.faults.extend(fault.map(|fault| (at, fault)));
    }

    /// Checks `condition`, which stands at `at`.
    fn condition(&mut self, at: usize, condition: &Condition) {
        let name = &condition.name;
        let checked = match &condition.compared {
            Some((text, _)) => self.rules.compared(name, text),
            None => self.rules.of(name).map(drop),
        };
        self.faults.extend(checked.err().map(|fault| (at, fault)));
        self.used.insert(name.clone());
    }

    /// Adds `node` to what is open.
    fn push(&mut self, node: Node) {
        let nodes = self.open.last_mut().map(|open| &mut open.nodes);
        let nodes = nodes.unwrap_or(&mut self.nodes);
        match (nodes.last_mut(), node) {
            (Some(Node::Text(Text::Written(before))), Node::Text(Text::Written(text))) => {
                before.push_str(&text);
            }
            (_, node) => nodes.push(node),
        }
    }

    /// Opens `kind`, unless too much is open.
    fn enter(&mut self, at: usize, kind: Kind) -> Option<()> {
        if self.open.len() >= Form::MAX_DEPTH {
            self.faults.push((at, FormFault::TooDeep));
            return None;
        }
        self.open.push(Open {
            at,
            kind,
            nodes: Vec::new(),
        });
        Some(())
    }

    /// Begins the element `name`.
    fn element(&mut self, at: usize, name: String, attributes: Vec<Attribute>) -> Option<()> {
        self.check(at, |rules, around| rules.element(&name, around));
        if self.rules.permitted.permits(&name) {
            let wrong = self.rules.attributes(&name, &attributes);
            let wrong = wrong.into_iter();
            self.faults
                .extend(wrong.map(|(within, fault)| (at + within, fault)));
        }
        let parts = attributes.iter().flat_map(|(_, _, value)| value);
        self.used.extend(parts.filter_map(|part| match part {
            Text::Value(name, _) => Some(name.clone()),
            Text::Written(_) => None,
        }));
        let attributes = attributes.into_iter();
        let attributes = attributes.map(|(_, name, value)| (name, value)).collect();
        if is_void(&name) {
            self.push(Node::Element {
                name,
                attributes,
                within: Vec::new(),
            });
            Some(())
        } else {
            self.enter(at, Kind::Element(name, attributes))
        }
    }

    /// Ends all that is open but for the first `keep`. All of it but the first is not closed as it should be.
    fn leave(&mut self, keep: usize) {
        let mut rest = self.open.split_off(keep);
        let mut last = None;
        while let Some(Open {
            at,
            kind,
            nodes: mut within,
        }) = rest.pop()
        {
            within.extend(last);
            let (node, fault) = match kind {
                Kind::Element(name, attributes) => {
                    let fault = FormFault::NotClosed(name.clone());
                    let element = Node::Element {
                        name,
                        attributes,
                        within,
                    };
                    (element, fault)
                }
                Kind::Choice(mut ways, condition) => {
                    ways.push((condition, within));
                    (Node::Choice(ways), FormFault::ConditionOpen)
                }
            };
            self.faults
                .extend((!rest.is_empty()).then_some((at, fault)));
            last = Some(node);
        }
        if let Some(node) = last {
            self.push(node);
        }
    }

    /// Ends the element `name`, whose end tag stands at `at`. One around the present condition is not ended.
    fn close(&mut self, at: usize, name: String) {
        let is_choice = |open: &Open| matches!(open.kind, Kind::Choice(..));
        let is = |open: &Open| matches!(&open.kind, Kind::Element(found, _) if *found == name);
        let from = self.open.iter().rposition(is_choice);
        let from = from.map_or(0, |at| at + 1);
        let open = self.open.iter().rposition(is).filter(|open| *open >= from);
        match open {
            Some(open) => self.leave(open),
            None => self.faults.push((at, FormFault::NotOpen(name))),
        }
    }

    /// Goes on with the `next` way of the present condition, or ends it.
    fn way(&mut self, at: usize, next: Next) {
        let is_choice = |open: &Open| matches!(open.kind, Kind::Choice(..));
        if let Some(open) = self.open.iter().rposition(is_choice) {
            self.leave(open + 1);
        }
        let present = self.open.last_mut().and_then(|open| match &mut open.kind {
            Kind::Choice(ways, now) => Some((ways, now, &mut open.nodes)),
            Kind::Element(..) => None,
        });
        match (present, next) {
            (Some((ways, now, nodes)), Next::Way(next)) if now.is_some() => {
                ways.push((std::mem::replace(now, next), std::mem::take(nodes)));
            }
            (Some(_), Next::End) => self.leave(self.open.len() - 1),
            _ => self.faults.push((at, FormFault::NoCondition)),
        }
    }

    /// Ends the form.
    fn end(&mut self) {
        while let Some(open) = self.open.last() {
            let fault = match &open.kind {
                Kind::Element(name, _) => FormFault::NotClosed(name.clone()),
                Kind::Choice(..) => FormFault::ConditionOpen,
            };
            self.faults.push((open.at, fault));
            self.leave(self.open.len() - 1);
        }
        let unused = self.rules.values.iter().map(|value| value.name().as_str());
        let unused = unused.filter(|name| !self.used.contains(*name));
        let unused = unused.map(|name| (0, FormFault::Unused(name.to_owned())));
        self.faults.extend(unused);
        if self.inside && insides(&self.nodes) != (1, 1) {
            self.faults.push((self.last, FormFault::InsideOnce));
        }
    }
}

/// The fewest and the most insides on any way through `nodes`.
fn insides(nodes: &[Node]) -> (usize, usize) {
    let each = nodes.iter().map(|node| match node {
        Node::Text(_) => (0, 0),
        Node::Inside => (1, 1),
        Node::Element { within, .. } => insides(within),
        Node::Choice(ways) => {
            let otherwise = ways.iter().all(|(condition, _)| condition.is_some());
            let counts = ways.iter().map(|(_, nodes)| insides(nodes));
            let counts: Vec<_> = counts.chain(otherwise.then_some((0, 0))).collect();
            let least = counts.iter().map(|(least, _)| *least).min();
            let most = counts.iter().map(|(_, most)| *most).max();
            (least.unwrap_or_default(), most.unwrap_or_default())
        }
    });
    each.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
}
