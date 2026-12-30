//! The tree that a browser makes of a page, for tests: `html5ever` builds it, and this keeps it.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

use html5ever::interface::{ElementFlags, NodeOrText, QuirksMode, TreeSink};
use html5ever::tendril::{StrTendril, TendrilSink as _};
use html5ever::{Attribute, ExpandedName, ParseOpts, QualName, local_name, ns, parse_document};

/// A part of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// An element, with its attributes and what it holds.
    Element(String, Vec<(String, String)>, Vec<Self>),
    /// Text, whole between two other parts.
    Text(String),
    /// A comment.
    Comment(String),
}

impl Part {
    /// What it holds.
    #[must_use]
    pub fn parts(&self) -> &[Self] {
        match self {
            Self::Element(_, _, parts) => parts,
            Self::Text(_) | Self::Comment(_) => &[],
        }
    }

    /// The name of the element, if it is one.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Element(name, _, _) => name,
            Self::Text(_) | Self::Comment(_) => "",
        }
    }

    /// Itself and everything in it, in the order of the page.
    #[must_use]
    pub fn all(&self) -> Vec<&Self> {
        let mut found = vec![self];
        found.extend(self.parts().iter().flat_map(Self::all));
        found
    }

    /// The same without the comments that `drops` names. Texts beside such a comment become one.
    #[must_use]
    pub fn without(&self, drops: &impl Fn(&str) -> bool) -> Self {
        let Self::Element(name, attributes, parts) = self else {
            return self.clone();
        };
        let mut kept: Vec<Self> = Vec::new();
        for part in parts {
            match (part, kept.last_mut()) {
                (Self::Comment(text), _) if drops(text) => {}
                (Self::Text(text), Some(Self::Text(before))) => before.push_str(text),
                _ => kept.push(part.without(drops)),
            }
        }
        Self::Element(name.clone(), attributes.clone(), kept)
    }
}

/// The first element `name` of `page`.
#[must_use]
pub fn element<'a>(page: &'a Part, name: &str) -> Option<&'a Part> {
    page.all().into_iter().find(|part| part.name() == name)
}

/// The page that a browser makes of `html`, as an element without a name.
///
/// ```
/// use testkit::tree::{element, read};
///
/// // A `<p>` ends a drawing.
/// let page = read("<svg><p><b>a</b></svg>");
/// assert!(element(&page, "svg").is_some_and(|svg| svg.parts().is_empty()));
/// assert!(element(&page, "b").is_some());
/// ```
#[must_use]
pub fn read(html: &str) -> Part {
    let root = parse_document(Tree(Node::new(Kind::Page)), ParseOpts::default())
        .one(StrTendril::from(html));
    root.part()
}

enum Kind {
    Page,
    Element,
    Text(RefCell<String>),
    Comment(String),
}

struct Node {
    /// Empty but for an element.
    name: QualName,
    attributes: RefCell<Vec<Attribute>>,
    kind: Kind,
    parent: RefCell<Weak<Node>>,
    children: RefCell<Vec<Rc<Node>>>,
}

impl Node {
    fn new(kind: Kind) -> Rc<Self> {
        Self::named(
            QualName::new(None, ns!(), local_name!("")),
            Vec::new(),
            kind,
        )
    }

    fn named(name: QualName, attributes: Vec<Attribute>, kind: Kind) -> Rc<Self> {
        Rc::new(Self {
            name,
            attributes: RefCell::new(attributes),
            kind,
            parent: RefCell::default(),
            children: RefCell::default(),
        })
    }

    fn part(&self) -> Part {
        let parts = || {
            self.children
                .borrow()
                .iter()
                .map(|node| node.part())
                .collect()
        };
        match &self.kind {
            Kind::Page => Part::Element(String::new(), Vec::new(), parts()),
            Kind::Element => {
                let attributes = self.attributes.borrow();
                let pairs = attributes
                    .iter()
                    .map(|one| (one.name.local.to_string(), one.value.to_string()));
                Part::Element(self.name.local.to_string(), pairs.collect(), parts())
            }
            Kind::Text(text) => Part::Text(text.borrow().clone()),
            Kind::Comment(text) => Part::Comment(text.clone()),
        }
    }

    /// Puts `child` in at `at`, or adds it to the text before that.
    fn insert(self: &Rc<Self>, at: usize, child: NodeOrText<Rc<Self>>) {
        let node = match child {
            NodeOrText::AppendNode(node) => {
                detach(&node);
                node
            }
            NodeOrText::AppendText(text) => {
                let children = self.children.borrow();
                let before = at.checked_sub(1).and_then(|before| children.get(before));
                if let Some(Kind::Text(before)) = before.map(|node| &node.kind) {
                    before.borrow_mut().push_str(&text);
                    return;
                }
                Self::new(Kind::Text(RefCell::new(text.to_string())))
            }
        };
        node.parent.replace(Rc::downgrade(self));
        let mut children = self.children.borrow_mut();
        let at = at.min(children.len());
        children.insert(at, node);
    }

    fn append(self: &Rc<Self>, child: NodeOrText<Rc<Self>>) {
        let end = self.children.borrow().len();
        self.insert(end, child);
    }
}

/// Where `node` is: in what, and at which place.
fn place(node: &Rc<Node>) -> Option<(Rc<Node>, usize)> {
    let parent = node.parent.borrow().upgrade()?;
    let at = parent
        .children
        .borrow()
        .iter()
        .position(|child| Rc::ptr_eq(child, node))?;
    Some((parent, at))
}

fn detach(node: &Rc<Node>) {
    if let Some((parent, at)) = place(node) {
        parent.children.borrow_mut().remove(at);
    }
}

struct Tree(Rc<Node>);

impl TreeSink for Tree {
    type Handle = Rc<Node>;
    type Output = Rc<Node>;
    type ElemName<'a> = ExpandedName<'a>;

    fn finish(self) -> Rc<Node> {
        self.0
    }

    fn parse_error(&self, _message: Cow<'static, str>) {}

    fn get_document(&self) -> Rc<Node> {
        Rc::clone(&self.0)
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
        Node::named(name, attributes, Kind::Element)
    }

    fn create_comment(&self, text: StrTendril) -> Rc<Node> {
        self.create_pi(StrTendril::new(), text)
    }

    /// HTML has no instructions: what looks like one is a comment.
    fn create_pi(&self, _target: StrTendril, data: StrTendril) -> Rc<Node> {
        Node::new(Kind::Comment(data.to_string()))
    }

    fn append(&self, parent: &Rc<Node>, child: NodeOrText<Rc<Node>>) {
        parent.append(child);
    }

    /// Only for a table, which is always somewhere, as no script takes it away here.
    fn append_based_on_parent_node(
        &self,
        element: &Rc<Node>,
        _previous: &Rc<Node>,
        child: NodeOrText<Rc<Node>>,
    ) {
        self.append_before_sibling(element, child);
    }

    fn append_doctype_to_document(&self, _: StrTendril, _: StrTendril, _: StrTendril) {}

    /// What a template holds is kept as what it is in.
    fn get_template_contents(&self, target: &Rc<Node>) -> Rc<Node> {
        Rc::clone(target)
    }

    fn same_node(&self, x: &Rc<Node>, y: &Rc<Node>) -> bool {
        Rc::ptr_eq(x, y)
    }

    fn set_quirks_mode(&self, _mode: QuirksMode) {}

    fn append_before_sibling(&self, sibling: &Rc<Node>, child: NodeOrText<Rc<Node>>) {
        if let NodeOrText::AppendNode(node) = &child {
            detach(node);
        }
        // Nothing is lost if it is nowhere.
        let (parent, at) = place(sibling).unwrap_or((Rc::clone(sibling), 0));
        parent.insert(at, child);
    }

    fn add_attrs_if_missing(&self, target: &Rc<Node>, attributes: Vec<Attribute>) {
        let mut own = target.attributes.borrow_mut();
        for attribute in attributes {
            if own.iter().all(|one| one.name != attribute.name) {
                own.push(attribute);
            }
        }
    }

    fn remove_from_parent(&self, target: &Rc<Node>) {
        detach(target);
    }

    fn reparent_children(&self, node: &Rc<Node>, new_parent: &Rc<Node>) {
        for child in node.children.take() {
            new_parent.append(NodeOrText::AppendNode(child));
        }
    }
}
