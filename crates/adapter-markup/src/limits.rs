//! The limits that keep reading HTML in step with its size (specs/016-content-rendering research
//! R3). HTML is built into a tree as the sanitizer builds it, but only the size of the tree is
//! kept, in small pieces, so that it stops soon after a limit is passed.

use std::borrow::Cow;
use std::cell::Cell;
use std::rc::Rc;

use application::markup::Excess;
use domain::html::PermittedHtml;
use html5ever::interface::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink};
use html5ever::{Attribute, ExpandedName, ParseOpts, QualName, local_name, ns, parse_fragment};

use crate::finish::lists_of;
use crate::tags::Token;

/// The most attributes on one tag.
pub(crate) const MAX_ATTRIBUTES: usize = 100;
/// The most elements inside each other.
const MAX_NESTING: usize = 100;
/// How deep the first element of a fragment is: inside the document and its root element.
const FRAGMENT_DEPTH: usize = 2;
/// How many times the size of the HTML the tags that a browser repeats may have, beyond
/// [`REPEATED_ALWAYS`].
const REPEATED_TIMES: usize = 4;
/// The bytes of repeated tags allowed in any HTML.
const REPEATED_ALWAYS: usize = 1 << 20;
/// What an attribute that holds an address counts as, as its address may become longer.
const ADDRESS_BYTES: usize = 2048;
/// The most steps the sanitizer may need to write runs of text: for each `&`, it searches the
/// rest of the run.
const MAX_TEXT_STEPS: u64 = 4_000_000_000;
/// The permitted elements that may be taken out all the same: links and images that lead nowhere,
/// form fields, and the entries of a list outside one.
const MAY_GO: [&str; 6] = ["a", "dd", "dt", "img", "input", "li"];
/// How many bytes are read between two looks at the limits.
const PIECE: usize = 4096;

/// Checks that the HTML `html`, whose tokens are `tokens`, can be read in step with its size, also
/// when what is not in `permitted`, or leads nowhere, is taken out of it.
pub(crate) fn check(html: &str, tokens: &[Token], permitted: &PermittedHtml) -> Result<(), Excess> {
    let written: usize = tokens
        .iter()
        .map(|token| match token {
            Token::Open(name, attributes) => size(
                name,
                attributes.iter().map(|(name, value)| (&**name, &**value)),
            ),
            _ => 0,
        })
        .sum();
    let most = written + REPEATED_TIMES * html.len() + REPEATED_ALWAYS;
    let mut parser = parse_fragment(
        Measure::of(permitted),
        ParseOpts::default(),
        QualName::new(None, ns!(html), local_name!("div")),
        Vec::new(),
        false,
    );
    let mut rest = html;
    while !rest.is_empty() {
        let (piece, after) = rest.split_at(rest.floor_char_boundary(PIECE));
        parser.process(StrTendril::from(piece));
        parser.tokenizer.sink.sink.within(most)?;
        rest = after;
    }
    parser.finish().within(most)
}

/// The bytes a start tag counts as.
fn size<'a>(name: &str, attributes: impl Iterator<Item = (&'a str, &'a str)>) -> usize {
    let attributes: usize = attributes
        .map(|(name, value)| {
            let address = if name == "href" { ADDRESS_BYTES } else { 0 };
            name.len() + value.len() + address
        })
        .sum();
    name.len() + attributes
}

/// An element of the tree: its name, and how many elements it is inside.
#[derive(Debug)]
struct Node {
    name: QualName,
    depth: Cell<usize>,
}

/// The measures of a tree while it is built.
struct Measure<'p> {
    permitted: &'p PermittedHtml,
    deepest: Cell<usize>,
    made: Cell<usize>,
    run: Cell<(u64, u64)>,
    steps: Cell<u64>,
}

impl<'p> Measure<'p> {
    fn of(permitted: &'p PermittedHtml) -> Self {
        Self {
            permitted,
            deepest: Cell::new(0),
            made: Cell::new(0),
            run: Cell::new((0, 0)),
            steps: Cell::new(0),
        }
    }

    /// Whether every measure is within its limit, with at most `most` bytes of start tags.
    fn within(&self, most: usize) -> Result<(), Excess> {
        if self.deepest.get() >= MAX_NESTING + FRAGMENT_DEPTH {
            Err(Excess::Nesting)
        } else if self.made.get() > most {
            Err(Excess::Formatting)
        } else if self.steps.get() > MAX_TEXT_STEPS {
            Err(Excess::Text)
        } else {
            Ok(())
        }
    }

    /// Adds `text` to the present run of text.
    fn text(&self, text: &str) {
        let (length, searches) = self.run.get();
        let more = text
            .bytes()
            .filter(|byte| matches!(byte, b'&' | 0xC2))
            .count() as u64;
        let now = (length + text.len() as u64, searches + more);
        self.steps
            .set(self.steps.get() + now.0 * now.1 - length * searches);
        self.run.set(now);
    }

    /// Puts `child` at `depth`.
    fn place(&self, depth: usize, child: NodeOrText<Rc<Node>>) {
        match child {
            NodeOrText::AppendNode(node) => {
                node.depth.set(depth);
                self.deepest.set(self.deepest.get().max(depth));
            }
            NodeOrText::AppendText(text) => self.text(&text),
        }
    }
}

impl TreeSink for Measure<'_> {
    type Handle = Rc<Node>;
    type Output = Self;
    type ElemName<'a>
        = ExpandedName<'a>
    where
        Self: 'a;

    fn finish(self) -> Self {
        self
    }

    fn parse_error(&self, _message: Cow<'static, str>) {}

    /// A fragment has no declaration, so the tree builder never gives one, nor sets a mode.
    fn get_document(&self) -> Rc<Node> {
        let none = StrTendril::new;
        self.append_doctype_to_document(none(), none(), none());
        self.create_comment(StrTendril::new())
    }

    fn elem_name<'a>(&'a self, target: &'a Rc<Node>) -> ExpandedName<'a> {
        target.name.expanded()
    }

    fn create_element(
        &self,
        name: QualName,
        attributes: Vec<Attribute>,
        _flags: ElementFlags,
    ) -> Rc<Node> {
        let pairs = attributes
            .iter()
            .map(|attribute| (&*attribute.name.local, &*attribute.value));
        self.made.set(self.made.get() + size(&name.local, pairs));
        // The writer escapes each value as a run of its own.
        let around = self.run.take();
        for attribute in &attributes {
            self.text(&attribute.value);
            self.run.take();
        }
        // An element that may be taken out leaves one run of the text before and after it.
        let stays = self.permitted.permits(&name.local) && !MAY_GO.contains(&&*name.local);
        self.run.set(if stays { (0, 0) } else { around });
        Rc::new(Node {
            name,
            depth: Cell::new(0),
        })
    }

    fn create_comment(&self, text: StrTendril) -> Rc<Node> {
        self.create_pi(StrTendril::new(), text)
    }

    /// A node that is not an element, and holds none.
    fn create_pi(&self, _target: StrTendril, _data: StrTendril) -> Rc<Node> {
        Rc::new(Node {
            name: QualName::new(None, ns!(), local_name!("")),
            depth: Cell::new(0),
        })
    }

    fn append(&self, parent: &Rc<Node>, child: NodeOrText<Rc<Node>>) {
        // Entries inside their list stay, so the text before one is a run of its own.
        if let NodeOrText::AppendNode(node) = &child
            && lists_of(&node.name.local).contains(&&*parent.name.local)
        {
            self.run.take();
        }
        self.place(parent.depth.get() + 1, child);
    }

    /// Content that a table cannot hold goes before the table, at its depth.
    fn append_based_on_parent_node(
        &self,
        element: &Rc<Node>,
        _previous: &Rc<Node>,
        child: NodeOrText<Rc<Node>>,
    ) {
        self.append_before_sibling(element, child);
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {
        self.set_quirks_mode(QuirksMode::NoQuirks);
    }

    fn get_template_contents(&self, target: &Rc<Node>) -> Rc<Node> {
        Rc::clone(target)
    }

    fn same_node(&self, x: &Rc<Node>, y: &Rc<Node>) -> bool {
        Rc::ptr_eq(x, y)
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Rc<Node>, child: NodeOrText<Rc<Node>>) {
        self.place(sibling.depth.get(), child);
    }

    fn add_attrs_if_missing(&self, _target: &Rc<Node>, _attributes: Vec<Attribute>) {}

    fn remove_from_parent(&self, _target: &Rc<Node>) {}

    /// Moves the children of `node` one element deeper at most, into one that is counted itself.
    fn reparent_children(&self, _node: &Rc<Node>, _new_parent: &Rc<Node>) {}
}
