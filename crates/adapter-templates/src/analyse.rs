//! Walks a template's tree through the HTML or XML, choosing the escaper of each output and finding the
//! places where none is safe (research R3).

use std::collections::BTreeMap;

use application::configuration::ProblemCode;

use crate::html::Place;
use crate::lex::Delimited;
use crate::parse::{Call, Found, Node, ends_in_css};
use crate::state::State;

/// What the walk of one template found.
#[derive(Debug, Default)]
pub(crate) struct Analysis {
    /// The escaper of each output, by the offset of its `{{`.
    pub(crate) escapers: BTreeMap<usize, &'static str>,
    /// Where each block begins, its layout's among them.
    pub(crate) blocks: BTreeMap<String, State>,
    /// Where the template ends.
    pub(crate) end: Option<State>,
}

struct Walk<'a> {
    /// The name of the format, for problems.
    format: &'static str,
    analysis: Analysis,
    found: &'a mut Vec<Found>,
    /// The blocks of the layout, for a template that builds on one.
    layout: Option<&'a BTreeMap<String, State>>,
    /// Where each enclosing block begins.
    within: Vec<State>,
    /// Where each enclosing recursive loop begins.
    loops: Vec<State>,
    /// The offset of each block of this template, by name.
    own: BTreeMap<String, usize>,
}

/// Walks `nodes` from the `start` of a document; `layout` holds the blocks of the layout that the
/// template builds on.
pub(crate) fn analyse(
    nodes: &[Node<'_>],
    start: State,
    layout: Option<&BTreeMap<String, State>>,
    found: &mut Vec<Found>,
) -> Analysis {
    let format = start.format();
    let mut walk = Walk {
        format,
        analysis: Analysis {
            blocks: layout.cloned().unwrap_or_default(),
            ..Analysis::default()
        },
        found,
        layout,
        within: Vec::new(),
        loops: Vec::new(),
        own: BTreeMap::new(),
    };
    let mut end = walk.nodes(nodes, start);
    end.normalize();
    walk.analysis.end = Some(end);
    walk.analysis
}

/// Where a partial of `format` may be included.
fn included(format: &str) -> &'static str {
    if format == "HTML" {
        "a partial is included only where HTML text is, outside tags, `<svg>`, and `<math>`"
    } else {
        "a partial is included only where XML text is, outside tags, comments, and CDATA"
    }
}

impl Walk<'_> {
    /// Whether the walk is outside every block of a template that builds on a layout, where nothing
    /// is shown.
    fn outside(&self) -> bool {
        self.layout.is_some() && self.within.is_empty()
    }

    /// Reports a problem, whose `message` has `{}` for the name of the format.
    fn problem(&mut self, code: ProblemCode, at: usize, message: &str, help: &str) {
        let message = message.replace("{}", self.format);
        self.found.push(Found::new(code, at, message, help));
    }

    fn nodes(&mut self, nodes: &[Node<'_>], mut state: State) -> State {
        for node in nodes {
            state = self.node(node, state);
        }
        state
    }

    fn node(&mut self, node: &Node<'_>, mut state: State) -> State {
        if self.outside() {
            let shown = match node {
                Node::Text { text, .. } if text.trim().is_empty() => return state,
                Node::Text { at, .. } | Node::Include { at, .. } => Some(*at),
                Node::Output { delimited, .. } => Some(delimited.start),
                _ => None,
            };
            if let Some(at) = shown {
                self.problem(
                    ProblemCode::TemplateSyntax,
                    at,
                    "a template that builds on a layout shows only its blocks, and this is outside them",
                    "move it into a block, or delete it",
                );
                return state;
            }
        }
        state.normalize();
        match node {
            Node::Text { text, .. } => {
                state.feed(text);
                state
            }
            Node::Output { delimited, call } => {
                self.output(delimited, *call, &mut state);
                state
            }
            Node::If {
                at,
                branches,
                otherwise,
            } => {
                let mut ends: Vec<State> = branches
                    .iter()
                    .map(|branch| self.nodes(branch, state.clone()))
                    .collect();
                if !otherwise {
                    ends.push(state.clone());
                }
                self.joined(
                    &ends,
                    *at,
                    "the branches of this `if` end in different places of the {}",
                )
                .unwrap_or(state)
            }
            Node::For {
                at,
                recursive: false,
                body,
                otherwise,
            } => self.repeat(*at, body, otherwise.as_deref(), state),
            Node::For {
                at,
                recursive: true,
                body,
                otherwise,
            } => self.recurse(*at, body, otherwise.as_deref(), &state),
            Node::With { at, body } => {
                let end = self.nodes(body, state.clone());
                self.joined(
                    &[state.clone(), end],
                    *at,
                    "`{% with %}` ends in another place of the {} than it begins",
                )
                .unwrap_or(state)
            }
            Node::Block { at, name, body } => {
                self.block(*at, name, body, &state);
                state
            }
            Node::Include { at, .. } => {
                if !state.is_text() {
                    self.problem(
                        ProblemCode::TemplateUnsafePlace,
                        *at,
                        included(self.format),
                        "move the include out of the tag or element",
                    );
                }
                state
            }
            Node::Extends { .. } => state,
        }
    }

    fn output(&mut self, output: &Delimited<'_>, call: Option<Call>, state: &mut State) {
        let at = output.start;
        if call == Some(Call::Loop) {
            // What the loop shows was escaped for where it begins.
            if self.loops.last() != Some(state) {
                self.problem(
                    ProblemCode::TemplateUnsafePlace,
                    at,
                    "`loop(…)` is used in another place of the {} than its loop begins",
                    "use it where the elements before it are closed, or in text when the loop begins in text",
                );
            }
            return;
        }
        if call == Some(Call::Super) {
            let message = match self.within.last() {
                _ if self.layout.is_none() => {
                    Some("`super()` is used in a template that builds on no layout")
                }
                Some(begun) if begun != state => {
                    Some("`super()` is used in another place of the {} than its block begins")
                }
                _ => None,
            };
            if let Some(message) = message {
                self.problem(
                    ProblemCode::TemplateUnsafePlace,
                    at,
                    message,
                    "write `{{ super() }}` directly inside its block",
                );
            }
            return;
        }
        match state.place() {
            Place::Text => {}
            Place::Escaped(escaper) => {
                self.analysis.escapers.insert(at, escaper);
                state.after_output();
            }
            // The escaper checks the whole output again: in `a ~ b|css` the filter saw only `b`.
            Place::Css(_) if ends_in_css(&output.tokens) => {
                self.analysis.escapers.insert(at, "__css");
            }
            Place::Css(message) => {
                let help = "show a colour or a number with the filter `css` last, as in `{{ settings.accent|css }}`, or choose a class";
                self.problem(ProblemCode::TemplateUnsafePlace, at, message, help);
            }
            Place::Refused(message, help) => {
                self.problem(ProblemCode::TemplateUnsafePlace, at, message, help);
            }
        }
    }

    /// The state that every way in `ends` leads to, or a problem.
    fn joined(&mut self, ends: &[State], at: usize, message: &str) -> Option<State> {
        let mut joined = ends.first().cloned();
        for end in ends {
            joined = joined.and_then(|state| state.join(end));
        }
        if joined.is_none() {
            self.problem(
                ProblemCode::TemplateBranches,
                at,
                message,
                "close every tag, attribute, and element in the branch where it is opened",
            );
        }
        joined
    }

    /// A loop, whose body may repeat, and what it shows when it has no items.
    fn repeat(
        &mut self,
        at: usize,
        body: &[Node<'_>],
        otherwise: Option<&[Node<'_>]>,
        state: State,
    ) -> State {
        let message = "the body of this `for` ends in another place of the {} than it begins";
        let before = self.found.len();
        let end = self.nodes(body, state.clone());
        let mut looped = self.joined(&[state.clone(), end], at, message);
        if let Some(entry) = looped.clone().filter(|entry| *entry != state) {
            self.found.truncate(before);
            let end = self.nodes(body, entry.clone());
            looped = self.joined(&[entry, end], at, message);
        }
        let Some(looped) = looped else {
            return state;
        };
        let other =
            otherwise.map_or_else(|| state.clone(), |nodes| self.nodes(nodes, state.clone()));
        self.joined(&[looped, other], at, message).unwrap_or(state)
    }

    /// A loop that may call itself, so that it has to end where it begins.
    fn recurse(
        &mut self,
        at: usize,
        body: &[Node<'_>],
        otherwise: Option<&[Node<'_>]>,
        state: &State,
    ) -> State {
        self.loops.push(state.clone());
        let end = self.nodes(body, state.clone());
        self.loops.pop();
        let other = self.nodes(otherwise.unwrap_or_default(), state.clone());
        if [end, other]
            .iter()
            .any(|end| state.join(end).as_ref() != Some(state))
        {
            self.problem(
                ProblemCode::TemplateBranches,
                at,
                "this recursive `for` ends in another place of the {} than it begins",
                "close every tag, attribute, and element in the loop, and use it only in text",
            );
        }
        state.clone()
    }

    fn block(&mut self, at: usize, name: &str, body: &[Node<'_>], state: &State) {
        if let Some(earlier) = self
            .own
            .insert(name.to_owned(), at)
            .filter(|earlier| *earlier != at)
        {
            self.own.insert(name.to_owned(), earlier);
            self.problem(
                ProblemCode::TemplateBlockTwice,
                at,
                "this block is defined twice in the template",
                "rename one of them",
            );
        }
        let begin = if let Some(layout) = self.layout.filter(|_| self.within.is_empty()) {
            if let Some(begin) = layout.get(name) {
                begin.clone()
            } else {
                self.problem(
                    ProblemCode::TemplateMissing,
                    at,
                    "the layout has no block of this name",
                    "check the name of the block in the layout",
                );
                return;
            }
        } else {
            state.clone()
        };
        self.analysis.blocks.insert(name.to_owned(), begin.clone());
        self.within.push(begin.clone());
        let end = self.nodes(body, begin.clone());
        self.within.pop();
        if begin.join(&end).as_ref() != Some(&begin) {
            self.problem(
                ProblemCode::TemplateBranches,
                at,
                "this block ends in another place of the {} than it begins",
                "close every tag, attribute, and element in the block where it is opened",
            );
        }
    }
}
