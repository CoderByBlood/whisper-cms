//! The widgets that a plugin offers to owners.

use std::collections::BTreeMap;

use super::WidgetName;
use crate::configuration::InvalidValue;
use crate::extension::ShownText;

/// The widgets that a plugin declares: what each is, for owners, by its name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OfferedWidgets(BTreeMap<WidgetName, ShownText>);

impl OfferedWidgets {
    /// The most widgets that a plugin can offer.
    pub const MAX: usize = 16;

    /// The widgets `all` with their descriptions.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn new(all: BTreeMap<WidgetName, ShownText>) -> Result<Self, InvalidValue> {
        if all.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else {
            Ok(Self(all))
        }
    }

    /// Every description, by the names of the widgets.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<WidgetName, ShownText> {
        &self.0
    }
}
