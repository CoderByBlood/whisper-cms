//! The capabilities that a site grants its extensions (specs/021-extension-sandbox-host research R7).

use std::collections::BTreeSet;

use super::ExtensionId;
use crate::configuration::InvalidValue;
use crate::extension::Capability;
use crate::proposal::ScriptSources;

/// What a site allows one extension to use. There is none for every extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grants {
    extension: ExtensionId,
    capabilities: BTreeSet<Capability>,
    scripts: ScriptSources,
}

impl Grants {
    /// Grants `capabilities` to `extension`, without scripts.
    ///
    /// # Errors
    ///
    /// As [`Self::with_scripts`].
    pub fn new(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
    ) -> Result<Self, InvalidValue> {
        Self::with_scripts(extension, capabilities, ScriptSources::default())
    }

    /// Grants `capabilities` to `extension`, and scripts from `scripts`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooFew`] without a capability, [`InvalidValue::Duplicate`] for one given
    /// twice, and [`InvalidValue::Malformed`] for `add-scripts` without addresses or without
    /// `propose-responses`, and for addresses without `add-scripts`.
    pub fn with_scripts(
        extension: ExtensionId,
        capabilities: Vec<Capability>,
        scripts: ScriptSources,
    ) -> Result<Self, InvalidValue> {
        let given = capabilities.len();
        let capabilities: BTreeSet<_> = capabilities.into_iter().collect();
        if given == 0 {
            Err(InvalidValue::TooFew { min: 1 })
        } else if capabilities.len() < given {
            Err(InvalidValue::Duplicate)
        } else if capabilities.contains(&Capability::AddScripts) == scripts.is_empty() {
            Err(InvalidValue::Malformed {
                reason: "`add-scripts` and `scripts`, the addresses that scripts may come from, \
                         must be given together",
            })
        } else if !scripts.is_empty() && !capabilities.contains(&Capability::ProposeResponses) {
            Err(InvalidValue::Malformed {
                reason: "`add-scripts` needs `propose-responses` too",
            })
        } else {
            Ok(Self {
                extension,
                capabilities,
                scripts,
            })
        }
    }

    /// Whom they are for.
    #[must_use]
    pub const fn extension(&self) -> &ExtensionId {
        &self.extension
    }

    /// Where scripts that it adds may come from; empty without `add-scripts`.
    #[must_use]
    pub const fn scripts(&self) -> &ScriptSources {
        &self.scripts
    }

    /// The capabilities; at least one.
    #[must_use]
    pub const fn capabilities(&self) -> &BTreeSet<Capability> {
        &self.capabilities
    }
}
