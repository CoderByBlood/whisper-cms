//! What a child theme and its parent are together: each part is the child's if it has one of that name, and
//! otherwise the parent's (specs/033-child-themes data-model.md, *Rules of resolving*).

use std::collections::BTreeMap;

/// Whose part it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// The theme's own: the child's, or that of a theme without a parent.
    Child,
    /// The parent's, which the child does not have.
    Parent,
}

/// The parts of a child theme and its parent, each with its value and whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged<K, V>(BTreeMap<K, (V, Origin)>);

impl<K, V> Default for Merged<K, V> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord, V> Merged<K, V> {
    /// The parts `own` of a theme without a parent.
    #[must_use]
    pub fn alone(own: impl IntoIterator<Item = (K, V)>) -> Self {
        merge(own, [])
    }

    /// The part `key`, and whose it is.
    #[must_use]
    pub fn get(&self, key: &K) -> Option<(&V, Origin)> {
        self.0.get(key).map(|(value, origin)| (value, *origin))
    }

    /// Every part, in the order of the keys.
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V, Origin)> {
        self.0
            .iter()
            .map(|(key, (value, origin))| (key, value, *origin))
    }

    /// How many parts there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The parts of a `child` theme and its `parent`: for a key that both have, the child's. The order in which
/// they are given does not matter.
///
/// ```
/// use domain::theme::inheritance::{Origin, merge};
///
/// let both = merge([("footer", 1)], [("footer", 2), ("header", 3)]);
/// assert_eq!(both.get(&"footer"), Some((&1, Origin::Child)));
/// assert_eq!(both.get(&"header"), Some((&3, Origin::Parent)));
/// assert_eq!(both.get(&"menu"), None);
/// ```
#[must_use]
pub fn merge<K: Ord, V>(
    child: impl IntoIterator<Item = (K, V)>,
    parent: impl IntoIterator<Item = (K, V)>,
) -> Merged<K, V> {
    let of = |origin| move |(key, value): (K, V)| (key, (value, origin));
    let parent = parent.into_iter().map(of(Origin::Parent));
    let child = child.into_iter().map(of(Origin::Child));
    // Of two with one key, the later one stays.
    Merged(parent.chain(child).collect())
}
