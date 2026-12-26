//! The places in a theme where menus can be shown (specs/034-navigation-menus data-model.md).

use std::collections::BTreeMap;

use crate::configuration::InvalidValue;
use crate::extension::ShownText;
use crate::menu::LocationName;

/// The locations that a theme declares: what each is for, for people, by its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Locations(BTreeMap<LocationName, ShownText>);

impl Locations {
    /// The most locations that a theme can declare.
    pub const MAX: usize = 16;

    /// The locations `all` with their descriptions.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn new(all: BTreeMap<LocationName, ShownText>) -> Result<Self, InvalidValue> {
        if all.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else {
            Ok(Self(all))
        }
    }

    /// These locations of a child theme, which may describe those of its `parent` anew, and the others of
    /// the parent. None can be taken away.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn over(&self, parent: &Self) -> Result<Self, InvalidValue> {
        let all = parent.0.iter().chain(&self.0);
        Self::new(
            all.map(|(name, text)| (name.clone(), text.clone()))
                .collect(),
        )
    }

    /// Every description, by the names of the locations.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<LocationName, ShownText> {
        &self.0
    }

    /// Whether the theme declares `location`.
    #[must_use]
    pub fn has(&self, location: &LocationName) -> bool {
        self.0.contains_key(location)
    }
}
