//! What an extension gets of what it requests (specs/021-extension-sandbox-host FR-011, FR-013).

use std::collections::BTreeSet;

use super::{Capability, Need, Requests};
use crate::proposal::ScriptSources;

/// The capabilities that an extension runs with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Access {
    granted: BTreeSet<Capability>,
    denied: BTreeSet<Capability>,
    scripts: ScriptSources,
}

impl Access {
    /// What an extension that requests `requests` gets from a site that grants it `grants`: what is
    /// both requested and granted. Grants that it does not request give it nothing.
    ///
    /// ```
    /// use std::collections::{BTreeMap, BTreeSet};
    /// use domain::extension::{Access, Capability, Need};
    ///
    /// let requests = BTreeMap::from([(Capability::Log, Need::Optional)]);
    /// let access = Access::decide(&requests, &BTreeSet::new());
    /// assert!(access.is_ok_and(|access| access.denied().contains(&Capability::Log)));
    /// ```
    ///
    /// # Errors
    ///
    /// Every required capability that is not granted. The extension must not be loaded then.
    pub fn decide(
        requests: &Requests,
        grants: &BTreeSet<Capability>,
    ) -> Result<Self, BTreeSet<Capability>> {
        let (granted, missing): (BTreeSet<_>, BTreeSet<_>) = requests
            .keys()
            .copied()
            .partition(|one| grants.contains(one));
        let required: BTreeSet<_> = missing
            .iter()
            .copied()
            .filter(|one| requests.get(one) == Some(&Need::Required))
            .collect();
        if required.is_empty() {
            Ok(Self {
                granted,
                denied: missing,
                scripts: ScriptSources::default(),
            })
        } else {
            Err(required)
        }
    }

    /// The same, with scripts from `sources` if it may add scripts at all.
    #[must_use]
    pub fn with_scripts(mut self, sources: &ScriptSources) -> Self {
        if self.granted.contains(&Capability::AddScripts) {
            self.scripts = sources.clone();
        }
        self
    }

    /// Where the scripts that it adds may come from.
    #[must_use]
    pub const fn scripts(&self) -> &ScriptSources {
        &self.scripts
    }

    /// What it may use.
    #[must_use]
    pub const fn granted(&self) -> &BTreeSet<Capability> {
        &self.granted
    }

    /// What it requests and can do without, and the site does not grant: each use is denied.
    #[must_use]
    pub const fn denied(&self) -> &BTreeSet<Capability> {
        &self.denied
    }
}
