//! How well an item matches: the published formula BM25 in whole numbers
//! (specs/030-site-search research R8).

use std::cmp::Reverse;

use super::Place;

/// How often an item has one thing that is sought, in each of [`Place::ALL`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Times {
    /// As it was typed.
    pub typed: [u32; 3],
    /// Another form of it: the larger number of those of its stems.
    pub forms: [u32; 3],
}

impl Times {
    /// Whether the item does not have it.
    #[must_use]
    pub fn is_none(&self) -> bool {
        self == &Self::default()
    }

    /// The times with the weight of each place, where another form counts half: twice the weight, so
    /// that it is a whole number.
    fn weighed(&self) -> u128 {
        let places = Place::ALL.map(|place| match place {
            Place::Title => 8_u128,
            Place::Summary => 4,
            Place::Text => 1,
        });
        places
            .into_iter()
            .zip(self.typed.into_iter().zip(self.forms))
            .map(|(weight, (typed, forms))| weight * (2 * u128::from(typed) + u128::from(forms)))
            .sum()
    }
}

/// How well an item matches; more is better.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Score(u64);

impl Score {
    /// The number.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }

    /// The score of an item for two things together.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self(self.0.saturating_add(other.0))
    }
}

/// What the items that visitors see have in common, against which one item is weighed. Hidden items are
/// never counted, as a visitor could notice them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scale {
    /// How many items there are.
    pub items: u64,
    /// How many words they have together.
    pub words: u64,
}

impl Scale {
    /// How much one thing counts that `having` of the items have: the fewer, the more.
    #[must_use]
    pub const fn rarity(self, having: u64) -> u64 {
        let all = logarithm(self.items.saturating_mul(2).saturating_add(2));
        all.saturating_sub(logarithm(having.saturating_mul(2).saturating_add(1)))
    }

    /// How well an item with `length` words matches one thing of `rarity` that it has as often as
    /// `times` says. Each further time adds less, and a long item needs more of them.
    ///
    /// ```
    /// # use domain::search::{Scale, Times};
    /// let scale = Scale { items: 10, words: 1_000 };
    /// let once = |place: usize| {
    ///     let mut times = Times::default();
    ///     times.typed[place] = 1;
    ///     scale.score(scale.rarity(2), &times, 100)
    /// };
    /// assert!(once(0) > once(1) && once(1) > once(2));
    /// ```
    #[must_use]
    pub fn score(self, rarity: u64, times: &Times, length: u64) -> Score {
        // times / (times + 1.2 · (0.25 + 0.75 · length / average)), where the average is words / items
        // and the times are twice as many, multiplied until every part is whole.
        let words = u128::from(self.words.max(1));
        let times = 5 * times.weighed() * words;
        let against = u128::from(length) * u128::from(self.items);
        let against = words.saturating_add(against.saturating_mul(3));
        let whole = times.saturating_add(against.saturating_mul(3)).max(1);
        let share = (times << 20) / whole;
        Score(rarity.saturating_mul(u64::try_from(share).unwrap_or(u64::MAX)))
    }
}

/// The logarithm of `number` to the base 2, in parts of 65,536, with straight lines between the powers.
const fn logarithm(number: u64) -> u64 {
    let zeros = number.leading_zeros();
    let whole = 63_u32.saturating_sub(zeros) as u64;
    let after = if zeros >= 63 {
        0
    } else {
        (number << zeros << 1) >> 48
    };
    (whole << 16) + after
}

/// The place of an item among the results: the best match first, then the newest, those without a date
/// last, and then by address. An index may have its own ways to write dates and addresses, `D` and `A`,
/// whose order is theirs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Standing<D, A> {
    score: Reverse<Score>,
    date: Reverse<Option<D>>,
    address: A,
}

impl<D, A> Standing<D, A> {
    /// The place by match.
    #[must_use]
    pub const fn by_match(score: Score, date: Option<D>, address: A) -> Self {
        Self {
            score: Reverse(score),
            date: Reverse(date),
            address,
        }
    }

    /// The place by date alone.
    #[must_use]
    pub const fn by_date(date: Option<D>, address: A) -> Self {
        Self::by_match(Score(0), date, address)
    }
}
