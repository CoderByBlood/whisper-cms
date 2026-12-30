//! Walks a template's tree through the HTML or XML, choosing the escaper of each output and finding the
//! places where none is safe (research R3).

use std::collections::BTreeMap;

use application::configuration::ProblemCode;

use crate::html::{Doubt, Fault, Place};
use crate::lex::Delimited;
use crate::parse::{Call, Found, Node, ends_in_css};
use crate::rewrite::position;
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
    /// The partials that are included where browsers may read some things in different ways, by the offset of
    /// their tag.
    pub(crate) both: BTreeMap<usize, String>,
}

/// A template to walk through.
#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
    /// Its name, as others write it.
    pub(crate) name: &'a str,
    pub(crate) text: &'a str,
}

struct Walk<'a> {
    source: Source<'a>,
    /// The name of the format, for problems.
    format: &'static str,
    analysis: Analysis,
    found: &'a mut Vec<Found>,
    /// The blocks of the layout, for a template that builds on one.
    layout: Option<&'a BTreeMap<String, State>>,
    /// The enclosing blocks: for one of the layout, where that shows it.
    within: Vec<Option<State>>,
    /// Where each enclosing recursive loop begins.
    loops: Vec<State>,
    /// The offset of each block of this template, by name.
    own: BTreeMap<String, usize>,
}

/// Walks `nodes`, the tree of `source`, from the `start` of a document; `layout` holds the blocks of the layout that the
/// template builds on.
pub(crate) fn analyse(
    source: Source<'_>,
    nodes: &[Node<'_>],
    start: State,
    layout: Option<&BTreeMap<String, State>>,
    found: &mut Vec<Found>,
) -> Analysis {
    let format = start.format();
    let mut walk = Walk {
        source,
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
    walk.analysis.end = Some(walk.nodes(nodes, start));
    walk.analysis
}

/// What to write instead of an address whose parts could give it a scheme.
const ADDRESS: &str = "give the whole address as one value, or write its scheme in the template";

/// What a problem after `doubt` says, and its help.
pub(crate) fn doubtful(doubt: &Doubt) -> (String, &'static str) {
    let (cause, help) = doubt.cause.told();
    let (line, template) = (doubt.line, &doubt.template);
    let message = format!(
        "browsers read what follows {cause} inside `<svg>`, `<math>`, `<select>`, or `<frameset>` in different \
         ways, as in line {line} of `{template}`, so nothing after it is escaped safely"
    );
    (message, help)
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

    /// Reports that what follows `doubt` is not safe at `at`.
    fn doubted(&mut self, at: usize, doubt: &Doubt) {
        let (message, help) = doubtful(doubt);
        self.problem(ProblemCode::TemplateUnsafePlace, at, &message, help);
    }

    /// Reads the text at `at`.
    fn text(&mut self, at: usize, text: &str, state: &mut State) {
        for (offset, fault) in state.feed(text) {
            let at = at + offset;
            let (code, message, help) = match fault {
                Fault::Doubt(cause) => {
                    let (line, _) = position(self.source.text, at);
                    let template = self.source.name.to_owned();
                    state.doubted(Doubt {
                        cause,
                        line,
                        template,
                    });
                    return;
                }
                Fault::Name => (
                    ProblemCode::TemplateBranches,
                    "the name of an attribute depends on an `if`, a loop, a `with`, or a block that begins or ends inside it",
                    "write the whole name in each branch, and a space after it",
                ),
                Fault::Colon => (
                    ProblemCode::TemplateUnsafePlace,
                    "a `:` after a value that begins an address lets the value be its scheme",
                    ADDRESS,
                ),
                Fault::Reference => (
                    ProblemCode::TemplateUnsafePlace,
                    "a character reference after a value that begins an address can let the value be its scheme",
                    ADDRESS,
                ),
                Fault::Refresh => (
                    ProblemCode::TemplateUnsafePlace,
                    "this `<meta>` is or can be a refresh, and has a value in its `content`",
                    "let the handler answer with a redirect, or write the whole `content` in the template",
                ),
            };
            self.problem(code, at, message, help);
        }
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
        if !matches!(node, Node::Text { .. } | Node::Output { .. }) {
            state.branch();
        }
        match node {
            Node::Text { text, at } => {
                self.text(*at, text, &mut state);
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
            } => self.recurse(*at, body, otherwise.as_deref(), state),
            Node::With { at, body } => {
                let end = self.nodes(body, state.clone());
                self.joined(
                    &[state.clone(), end],
                    *at,
                    "`{% with %}` ends in another place of the {} than it begins",
                )
                .unwrap_or(state)
            }
            Node::Block { at, name, body } => self.block(*at, name, body, state),
            Node::Include { at, name } => {
                if state.is_both() {
                    self.analysis.both.insert(*at, name.clone());
                } else if let Some(doubt) = state.doubt().cloned() {
                    self.doubted(*at, &doubt);
                } else if !state.is_text() {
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
            if !self.loops.last().is_some_and(|begun| begun.covers(state)) {
                self.problem(
                    ProblemCode::TemplateUnsafePlace,
                    at,
                    "`loop(…)` is used in another place of the {} than its loop begins",
                    "use it where the elements before it are closed, or in text when the loop begins in text",
                );
            }
            state.after();
            return;
        }
        if call == Some(Call::Super) {
            let wrong = match self.within.last() {
                _ if self.layout.is_none() => Some((
                    "`super()` is used in a template that builds on no layout",
                    "delete it, or name the layout with `extends`",
                )),
                Some(None) => Some((
                    "`super()` is used in a block that the layout has not, so there is no block to show",
                    "delete it, or check the name of the block in the layout",
                )),
                Some(Some(begun)) if !begun.covers(state) => Some((
                    "`super()` is used in another place of the {} than the layout shows its block",
                    "write `{{ super() }}` in the same place as in the layout, directly inside its block",
                )),
                _ => None,
            };
            if let Some((message, help)) = wrong {
                self.problem(ProblemCode::TemplateUnsafePlace, at, message, help);
            }
            state.after();
            return;
        }
        if let Some(doubt) = state.doubt().cloned() {
            self.doubted(at, &doubt);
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

    /// Reports the part at `at` that has to end in the place where it begins, and does not.
    fn unlike(&mut self, at: usize, end: &State, message: &str, help: &str) {
        if let Some(doubt) = end.doubt() {
            self.doubted(at, doubt);
        } else {
            self.problem(ProblemCode::TemplateBranches, at, message, help);
        }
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
        let mut entry = state.clone();
        // Each round begins where one before it may have ended: the states permit less and less, so this ends.
        let looped = loop {
            let end = self.nodes(body, entry.clone());
            match self.joined(&[entry.clone(), end], at, message) {
                Some(looped) if looped != entry => {
                    self.found.truncate(before);
                    entry = looped;
                }
                Some(looped) => break looped,
                None => return state,
            }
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
        mut state: State,
    ) -> State {
        // A round may follow another at once.
        state.after();
        self.loops.push(state.clone());
        let end = self.nodes(body, state.clone());
        self.loops.pop();
        let other = self.nodes(otherwise.unwrap_or_default(), state.clone());
        if let Some(end) = [end, other].iter().find(|end| !state.covers(end)) {
            self.unlike(
                at,
                end,
                "this recursive `for` ends in another place of the {} than it begins",
                "close every tag, attribute, and element in the loop, and use it only in text",
            );
        }
        state
    }

    /// A block, and where the template goes on after it.
    fn block(&mut self, at: usize, name: &str, body: &[Node<'_>], mut state: State) -> State {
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
        state.begin();
        let shown = self.layout.and_then(|layout| layout.get(name)).cloned();
        let outside = self.outside();
        if outside && shown.is_none() {
            self.problem(
                ProblemCode::TemplateMissing,
                at,
                "the layout has no block of this name",
                "check the name of the block in the layout",
            );
            return state;
        }
        // The layout shows it in its own place too.
        if !outside && shown.as_ref().is_some_and(|shown| !shown.covers(&state)) {
            self.problem(
                ProblemCode::TemplateUnsafePlace,
                at,
                "this block of the layout is used in another place of the {} than the layout shows it",
                "use the block in the same place as in the layout, or give it a name that the layout has not",
            );
            return state;
        }
        let begin = shown.clone().unwrap_or_else(|| state.clone());
        self.analysis.blocks.insert(name.to_owned(), begin.clone());
        self.within.push(shown);
        let end = self.nodes(body, begin.clone());
        self.within.pop();
        let mut after = begin;
        after.after();
        if !after.covers(&end) {
            self.unlike(
                at,
                &end,
                "this block ends in another place of the {} than it begins",
                "close every tag, attribute, and element in the block where it is opened",
            );
        }
        if outside { state } else { after }
    }
}
