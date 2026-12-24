//! What an extension gets of what it requests (specs/021-extension-sandbox-host FR-011, FR-013).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{Capability, Manifest, Need, Requests};
use crate::policy::Grants;
use crate::proposal::ScriptSources;
use crate::service::ServiceGrants;
use crate::setting::Settings;

/// The capabilities that an extension runs with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Access {
    granted: BTreeSet<Capability>,
    denied: BTreeSet<Capability>,
    scripts: ScriptSources,
    services: ServiceGrants,
    settings: Option<Arc<Settings>>,
}

impl Access {
    /// What the extension with this `manifest` gets from a site whose `grants` for it are these. It
    /// may call services only if the grant names one that it declares, and wait only for one that it
    /// declares and is granted so.
    ///
    /// # Errors
    ///
    /// As [`Self::decide`].
    pub fn of(manifest: &Manifest, grants: Option<&Grants>) -> Result<Self, BTreeSet<Capability>> {
        let services = grants.map(|grants| grants.services().among(&manifest.services));
        let services = services.unwrap_or_default();
        let given = grants.into_iter().flat_map(Grants::capabilities).copied();
        let given = given.filter(|one| match one {
            Capability::CallServices => !services.is_empty(),
            Capability::WaitForServices => services.waits(),
            _ => true,
        });
        let access = Self::decide(&manifest.capabilities, &given.collect())?;
        let scripts = grants.map(|grants| grants.scripts().clone());
        Ok(access
            .with_scripts(&scripts.unwrap_or_default())
            .with_services(services))
    }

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
                services: ServiceGrants::default(),
                settings: None,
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

    /// The same, with `services` if it may call any at all. None is waited for if it may not wait.
    #[must_use]
    pub fn with_services(mut self, services: ServiceGrants) -> Self {
        if self.granted.contains(&Capability::CallServices) {
            self.services = if self.granted.contains(&Capability::WaitForServices) {
                services
            } else {
                services.without_waiting()
            };
        }
        self
    }

    /// The same, with its own `settings` if it may read them at all.
    #[must_use]
    pub fn with_settings(mut self, settings: Arc<Settings>) -> Self {
        if self.granted.contains(&Capability::ReadSettings) {
            self.settings = Some(settings);
        }
        self
    }

    /// Its settings, if it may read them.
    #[must_use]
    pub const fn settings(&self) -> Option<&Arc<Settings>> {
        self.settings.as_ref()
    }

    /// The services that it may call.
    #[must_use]
    pub const fn services(&self) -> &ServiceGrants {
        &self.services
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
