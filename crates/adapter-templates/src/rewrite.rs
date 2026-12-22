//! The template that the engine compiles: each output that is not in text given its escaper,
//! `{{ e }}` in an attribute becoming `{{ (e)|__attr }}`; the engine's formatter escapes text. Calls of
//! `asset` become calls of `__asset`, which no field of a context can hide. Only text inside tags is
//! added, so the offsets of the additions map every position of the engine back to the file (research
//! R10).

use std::collections::BTreeMap;

use crate::parse::Node;

/// The text added at each offset of the file, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Additions(Vec<(usize, usize)>);

/// `source` with the escapers of `escapers` written into its outputs, and the `calls` of `asset` marked.
pub(crate) fn rewrite(
    source: &str,
    nodes: &[Node<'_>],
    calls: &[usize],
    escapers: &BTreeMap<usize, &'static str>,
) -> (String, Additions) {
    let mut inserts: Vec<(usize, String)> = Vec::new();
    outputs(nodes, &mut |start, inner, close| {
        if let Some(escaper) = escapers.get(&start) {
            inserts.push((inner, "(".to_owned()));
            inserts.push((close, format!(")|{escaper}")));
        }
    });
    inserts.extend(calls.iter().map(|&at| (at, "__".to_owned())));
    inserts.sort_by_key(|(at, _)| *at);
    let mut rewritten = String::with_capacity(source.len() + inserts.len() * 8);
    let mut from = 0;
    let mut additions = Vec::with_capacity(inserts.len());
    for (at, text) in inserts {
        rewritten.push_str(source.get(from..at).unwrap_or_default());
        rewritten.push_str(&text);
        additions.push((at, text.len()));
        from = at;
    }
    rewritten.push_str(source.get(from..).unwrap_or_default());
    (rewritten, Additions(additions))
}

/// Calls `found` with the offsets of `{{`, of its inside, and of its end, for every output.
fn outputs(nodes: &[Node<'_>], found: &mut impl FnMut(usize, usize, usize)) {
    for node in nodes {
        match node {
            Node::Output { delimited, .. } => {
                found(delimited.start, delimited.inner, delimited.close);
            }
            Node::If { branches, .. } => branches.iter().for_each(|branch| outputs(branch, found)),
            Node::For {
                body, otherwise, ..
            } => {
                outputs(body, found);
                outputs(otherwise.as_deref().unwrap_or_default(), found);
            }
            Node::With { body, .. } | Node::Block { body, .. } => outputs(body, found),
            Node::Text { .. } | Node::Include { .. } | Node::Extends { .. } => {}
        }
    }
}

impl Additions {
    /// The offset in the file of `offset` in the rewritten template; one inside an addition is
    /// where the addition is.
    pub(crate) fn original(&self, offset: usize) -> usize {
        let mut added = 0;
        for &(at, length) in &self.0 {
            if offset < at + added {
                break;
            }
            if offset < at + added + length {
                return at;
            }
            added += length;
        }
        offset - added
    }
}

/// The line and column, from 1, of `offset` in `text`; the column counts characters.
pub(crate) fn position(text: &str, offset: usize) -> (u32, u32) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        + 1;
    (
        u32::try_from(line).unwrap_or(u32::MAX),
        u32::try_from(column).unwrap_or(u32::MAX),
    )
}
