//! Where each component is in the final HTML (specs/036-content-components research R8).

use std::collections::BTreeMap;

use domain::component::{ComponentTag, Values};
use domain::html::KeptUse;

use super::{PLACE, mark, number};
use crate::tags::{Token, write};

/// A place in what a component shows.
#[derive(Clone, Copy)]
pub(super) enum Side {
    /// Where it begins.
    Start,
    /// Where what stands between its tags begins.
    Inside,
    /// Where that ends.
    Outside,
    /// Where it ends.
    End,
}

/// The marks of the place `side` of the component `number`: the number that they have is four times that of the
/// component, and that of the side.
pub(super) fn marks(number: usize, side: Side) -> [Token; 2] {
    [
        mark(number * 4 + side as usize),
        Token::Close(PLACE.to_owned()),
    ]
}

/// `html` without the marks of places, and the uses that they are for. `tokens` are what it was made of, with every
/// mark in its order, and `shown` are all components by their numbers. `None` if a mark is lost or in another order
/// than it was written.
pub(super) fn take(
    html: &str,
    tokens: &[Token],
    shown: Vec<(ComponentTag, Values)>,
) -> Option<(String, Vec<KeptUse>)> {
    let mut rest = html;
    let mut kept = String::with_capacity(html.len());
    let mut places: BTreeMap<usize, usize> = BTreeMap::new();
    for place in tokens.iter().filter_map(number) {
        let written = write(&[mark(place), Token::Close(PLACE.to_owned())]);
        let (text, following) = rest.split_once(&written)?;
        kept.push_str(text);
        rest = following;
        places.insert(place, kept.len());
    }
    kept.push_str(rest);
    let uses = shown
        .into_iter()
        .enumerate()
        .map(|(number, (tag, values))| {
            let at = |side: Side| places.get(&(number * 4 + side as usize)).copied();
            let whole = at(Side::Start).unwrap_or_default()..at(Side::End).unwrap_or_default();
            let inside = at(Side::Inside).zip(at(Side::Outside));
            KeptUse {
                tag,
                values,
                whole,
                inside: inside.map(|(from, to)| from..to),
            }
        });
    Some((kept, uses.collect()))
}
