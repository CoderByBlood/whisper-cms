//! The parts of a page in which browsers do not agree on whether an element's content is text
//! (specs/089-page-feed-repairs research R5).
//!
//! From `<svg>`, `<math>`, `<select>`, or `<frameset>` on, only what is the same in both readings is accepted.
//! So the one thing to know is where such a part surely ends: at its end tag, if nothing is open in it that
//! would make a browser ignore the tag.

/// Such a part, from its first element on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// The elements in it that are open and matter, the outermost first.
    Ordered(Vec<(Kind, String)>),
    /// Its elements are not closed in order, so it goes on to the end of the page: how many drawings and
    /// formulas are open by their tags.
    Loose(usize),
}

/// What an open element is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// `<svg>` or `<math>`.
    Drawing,
    /// An element of a drawing or a formula that holds HTML.
    Point,
    /// `<select>`.
    Choice,
    /// An element of HTML.
    Html,
}

/// The elements of drawings and formulas that hold HTML, but for `<title>`, whose content may be only text.
const POINTS: [&str; 8] = [
    "foreignobject",
    "desc",
    "annotation-xml",
    "mi",
    "mo",
    "mn",
    "ms",
    "mtext",
];

/// The elements of HTML that have no content.
const VOID: [&str; 18] = [
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "image", "img",
    "input", "keygen", "link", "meta", "param", "source", "wbr",
];

/// The elements of HTML that end a drawing or a formula, and `<font>`, which does with some attributes.
const BREAKING: [&str; 45] = [
    "b",
    "big",
    "blockquote",
    "body",
    "br",
    "center",
    "code",
    "dd",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "hr",
    "i",
    "img",
    "li",
    "listing",
    "menu",
    "meta",
    "nobr",
    "ol",
    "p",
    "pre",
    "ruby",
    "s",
    "small",
    "span",
    "strike",
    "strong",
    "sub",
    "sup",
    "table",
    "tt",
    "u",
    "ul",
    "var",
];

/// Whether `tag` begins a drawing or a formula.
pub(super) fn draws(tag: &str) -> bool {
    tag == "svg" || tag == "math"
}

/// Whether an end tag `tag` says nothing of what is open.
fn aside(tag: &str) -> bool {
    // Browsers make a new line of `</br>`, which ends a drawing.
    (tag != "br" && VOID.contains(&tag))
        || tag == "option"
        || tag == "optgroup"
        || super::textual(tag)
}

impl Part {
    /// The part that the start tag `tag` begins, if it begins one; `closed` when it ends with `/>`.
    pub(super) fn begun(tag: &str, closed: bool) -> Option<Self> {
        match tag {
            "svg" | "math" => {
                (!closed).then(|| Self::Ordered(vec![(Kind::Drawing, tag.to_owned())]))
            }
            "select" => Some(Self::Ordered(vec![(Kind::Choice, tag.to_owned())])),
            // Nothing ends it: what follows its end tag is ignored too.
            "frameset" => Some(Self::Loose(0)),
            _ => None,
        }
    }

    /// How many drawings and formulas are open.
    pub(super) fn drawings(&self) -> usize {
        match self {
            Self::Ordered(open) => open
                .iter()
                .filter(|(kind, _)| *kind == Kind::Drawing)
                .count(),
            Self::Loose(depth) => *depth,
        }
    }

    /// This part after the start tag `tag`, which is none of an element whose content is text.
    pub(super) fn open(self, tag: &str, closed: bool) -> Self {
        let depth = self.drawings() + usize::from(draws(tag) && !closed);
        let Self::Ordered(mut open) = self else {
            return Self::Loose(depth);
        };
        let holds = open.last().map(|(kind, _)| *kind);
        let only_drawings = open.iter().all(|(kind, _)| *kind == Kind::Drawing);
        let kind = match (holds, tag) {
            (_, "frameset") => return Self::Loose(depth),
            (_, "svg" | "math") => Some(Kind::Drawing),
            // The browser is back in what holds the drawing, so what follows is open there.
            (Some(Kind::Drawing), _) if !only_drawings && BREAKING.contains(&tag) => {
                return Self::Loose(depth);
            }
            (_, "select") => Some(Kind::Choice),
            (Some(Kind::Drawing), _) => POINTS.contains(&tag).then_some(Kind::Point),
            (Some(Kind::Choice), "option" | "optgroup") => None,
            _ if VOID.contains(&tag) => None,
            // HTML does not know `/>`, so the element stays open.
            _ if closed => return Self::Loose(depth),
            _ => Some(Kind::Html),
        };
        let stays = !closed || kind == Some(Kind::Choice);
        open.extend(kind.filter(|_| stays).map(|kind| (kind, tag.to_owned())));
        Self::Ordered(open)
    }

    /// This part after the end tag `tag`; `None` when it has ended.
    pub(super) fn close(self, tag: &str) -> Option<Self> {
        let depth = self.drawings();
        let depth = depth.saturating_sub(usize::from(draws(tag)));
        let Self::Ordered(mut open) = self else {
            return Some(Self::Loose(depth));
        };
        let drawn = |(kind, _): &(Kind, String)| matches!(kind, Kind::Drawing | Kind::Point);
        let Some(at) = open.iter().rposition(|(_, name)| name == tag) else {
            // It could end something in the drawing that is not kept, with what is open in that.
            let holds = open.iter().any(|(kind, _)| *kind == Kind::Point);
            let loose = holds && !aside(tag);
            return Some(if loose {
                Self::Loose(depth)
            } else {
                Self::Ordered(open)
            });
        };
        let within = open.split_off(at);
        let mut within = within.iter();
        let ends = within.next().is_some_and(drawn);
        if !within.all(|one| ends && drawn(one)) {
            return Some(Self::Loose(depth));
        }
        (!open.is_empty()).then_some(Self::Ordered(open))
    }

    /// Where two ways lead to that meet here, in different parts or one of them in none; `None` if they do not
    /// agree on the drawings that are open.
    pub(super) fn either(one: Option<&Self>, another: Option<&Self>) -> Option<Self> {
        let depth = |part: Option<&Self>| part.map_or(0, Self::drawings);
        (depth(one) == depth(another)).then(|| Self::Loose(depth(one)))
    }
}
