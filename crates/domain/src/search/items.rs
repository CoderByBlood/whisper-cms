//! The words of an item.

use std::sync::Arc;

use super::{Form, Language, Vocabulary};

/// Where a word of an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// In its title.
    Title,
    /// In its excerpt, or in the name of one of its terms or of a term above it.
    Summary,
    /// In its body, or in a searchable field.
    Text,
}

impl Place {
    /// Every place, the weightiest first.
    pub const ALL: [Self; 3] = [Self::Title, Self::Summary, Self::Text];
}

/// A word at its position in a place. Words that follow each other in one text have positions that do.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spot {
    position: u32,
    form: Arc<Form>,
}

impl Spot {
    /// The position.
    #[must_use]
    pub const fn position(&self) -> u32 {
        self.position
    }

    /// The word, and its stems.
    #[must_use]
    pub fn form(&self) -> &Form {
        &self.form
    }
}

/// The words of an item, in each place.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ItemWords {
    title: Vec<Spot>,
    summary: Vec<Spot>,
    text: Vec<Spot>,
}

impl ItemWords {
    /// The words of `texts` in `language`. The same texts have the same words on every platform.
    ///
    /// ```
    /// # use domain::search::{ItemWords, Language, Place};
    /// let english = Language::new("en").unwrap();
    /// let words = ItemWords::of([(Place::Title, "Two Boats")], Some(&english));
    /// let boats = words.spots(Place::Title)[1].form();
    /// assert_eq!((boats.word().as_str(), boats.stems()[0].as_str()), ("boats", "boat"));
    /// ```
    pub fn of<'a>(
        texts: impl IntoIterator<Item = (Place, &'a str)>,
        language: Option<&Language>,
    ) -> Self {
        Vocabulary::new(language).item(texts)
    }

    /// The words of `place`, in order.
    #[must_use]
    pub fn spots(&self, place: Place) -> &[Spot] {
        match place {
            Place::Title => &self.title,
            Place::Summary => &self.summary,
            Place::Text => &self.text,
        }
    }

    /// How many words there are in all places.
    #[must_use]
    pub fn length(&self) -> u64 {
        Place::ALL
            .into_iter()
            .map(|place| u64::try_from(self.spots(place).len()).unwrap_or(u64::MAX))
            .sum()
    }
}

impl Vocabulary {
    /// The words of an item that has `texts`. Each text is apart from the others, so that no phrase
    /// begins in one and ends in the next.
    pub fn item<'a>(&mut self, texts: impl IntoIterator<Item = (Place, &'a str)>) -> ItemWords {
        let mut words = ItemWords::default();
        for (place, text) in texts {
            let spots = match place {
                Place::Title => &mut words.title,
                Place::Summary => &mut words.summary,
                Place::Text => &mut words.text,
            };
            let mut position = spots
                .last()
                .map_or(0, |last| last.position.saturating_add(2));
            self.read(text, |token| {
                spots.push(Spot {
                    position,
                    form: Arc::clone(&token.form),
                });
                position = position.saturating_add(1);
            });
        }
        words
    }
}
