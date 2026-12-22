//! The order in which a site's plugins run (specs/026-plugin-response-proposals research R11).

use crate::configuration::InvalidValue;
use crate::policy::ExtensionId;

/// The plugins that run before all others, in this order. The others follow by their full names.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PluginOrder(Vec<ExtensionId>);

impl PluginOrder {
    /// The most plugins that it can name.
    pub const MAX: usize = 1_000;

    /// Checks an order.
    ///
    /// ```
    /// use domain::extension::PluginOrder;
    /// use domain::policy::ExtensionId;
    ///
    /// let (a, b) = (ExtensionId::parse("acme/a")?, ExtensionId::parse("beta/b")?);
    /// let order = PluginOrder::new(vec![b.clone()]).map_err(|(_, error)| error)?;
    /// assert!(order.rank(&b) < order.rank(&a));
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The position of the first name that has a problem, and the problem:
    /// [`InvalidValue::TooMany`] or [`InvalidValue::Duplicate`].
    pub fn new(names: Vec<ExtensionId>) -> Result<Self, (usize, InvalidValue)> {
        if names.len() > Self::MAX {
            return Err((Self::MAX, InvalidValue::TooMany { max: Self::MAX }));
        }
        let mut before = names.iter().enumerate();
        let twice = before.find(|(at, name)| names.iter().take(*at).any(|one| one == *name));
        match twice {
            Some((at, _)) => Err((at, InvalidValue::Duplicate)),
            None => Ok(Self(names)),
        }
    }

    /// The names, in order.
    #[must_use]
    pub fn names(&self) -> &[ExtensionId] {
        &self.0
    }

    /// Where `extension` is: its place, or the number of names for all that are not named.
    #[must_use]
    pub fn rank(&self, extension: &ExtensionId) -> usize {
        let place = self.0.iter().position(|one| one == extension);
        place.unwrap_or(self.0.len())
    }
}
