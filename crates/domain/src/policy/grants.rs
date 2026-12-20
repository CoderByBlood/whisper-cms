//! The capabilities that a site grants its extensions (specs/021-extension-sandbox-host research R7).

use std::collections::BTreeSet;

use super::ExtensionId;
use crate::configuration::InvalidValue;
use crate::extension::Capability;

/// What a site allows one extension to use. There is none for every extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    extension: ExtensionId,
    capabilities: BTreeSet<Capability>,
}

impl Grants {
    /// Grants `capabilities` to `extension`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a capability, and [`InvalidValue::Duplicate`] for one given
    /// twice.
    pub fn new(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
    ) -> Result<Self, InvalidValue> {
        let given = capabilities.len();
        let capabilities: BTreeSet<_> = capabilities.into_iter().collect();
        if given == 0 {
            Err(InvalidValue::TooFew { min: 1 })
        } else if capabilities.len() < given {
            Err(InvalidValue::Duplicate)
        } else {
            Ok(Self {
                extension,
                capabilities,
            })
        }
    }

    /// Whom they are for.
    #[must_use]
    pub const fn extension(&self) -> &ExtensionId {
        &self.extension
    }

    /// The capabilities; at least one.
    #[must_use]
    pub const fn capabilities(&self) -> &BTreeSet<Capability> {
        &self.capabilities
    }
}
