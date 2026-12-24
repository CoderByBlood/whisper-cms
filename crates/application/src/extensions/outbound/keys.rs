//! Taking the keys of services at the start (specs/028-outbound-network research R9).

use std::collections::BTreeMap;
use std::sync::Arc;

use domain::policy::ExtensionId;
use domain::secrets::{SecretName, SecretValue};
use domain::service::{ServiceHost, ServiceKey};

use super::ServiceTable;
use crate::extensions::SecretProblem;
use crate::secrets::SecretsError;

/// The keys of the services that want one and whose secret is there. No text form shows one.
#[derive(Debug, Default)]
pub struct ServiceKeys(BTreeMap<(ExtensionId, ServiceHost), Arc<ServiceKey>>);

impl ServiceKeys {
    /// Whether `plugin` has a key for `service`.
    #[must_use]
    pub fn has(&self, plugin: &ExtensionId, service: &ServiceHost) -> bool {
        self.get(plugin, service).is_some()
    }

    /// The key that `plugin` needs for `service`.
    pub(in crate::extensions) fn get(
        &self,
        plugin: &ExtensionId,
        service: &ServiceHost,
    ) -> Option<Arc<ServiceKey>> {
        let key = self.0.get(&(plugin.clone(), service.clone()));
        key.map(Arc::clone)
    }
}

/// A service that is not called until the server is started again with its key.
#[derive(Debug)]
pub struct KeyWarning {
    /// The plugin.
    pub plugin: ExtensionId,
    /// The service.
    pub service: ServiceHost,
    /// The full name of the secret.
    pub secret: SecretName,
    /// What is wrong with it.
    pub problem: SecretProblem,
}

/// The keys of the granted services of `table`, whose secrets `read` gives: it is asked once for each,
/// and not at all if none is needed. Gives also the services that have none.
pub fn take_keys(
    table: &ServiceTable,
    mut read: impl FnMut(&SecretName) -> Result<SecretValue, SecretsError>,
) -> (ServiceKeys, Vec<KeyWarning>) {
    let mut keys = ServiceKeys::default();
    let mut warnings = Vec::new();
    // Each value is wiped from memory when this ends.
    let mut values = BTreeMap::new();
    for (plugin, services, grants) in table.plugins() {
        // Names that are too long were refused with the package.
        let secrets = services.secrets(plugin).unwrap_or_default();
        let granted = services.all().iter();
        let granted = granted.filter(|(host, _)| grants.get(host).is_some());
        for (host, service) in granted {
            let needed = service.key().and_then(|need| {
                let secret = secrets.get(&need.secret);
                secret.map(|secret| (&need.by, secret))
            });
            let Some((by, secret)) = needed else {
                continue;
            };
            let value = values.entry(secret.clone()).or_insert_with(|| read(secret));
            let key = match value {
                Ok(value) => ServiceKey::new(by, value).map_err(SecretProblem::Unfit),
                Err(error) => Err(SecretProblem::Unread(error.clone())),
            };
            match key {
                Ok(key) => {
                    let place = (plugin.clone(), host.clone());
                    keys.0.insert(place, Arc::new(key));
                }
                Err(problem) => warnings.push(KeyWarning {
                    plugin: plugin.clone(),
                    service: host.clone(),
                    secret: secret.clone(),
                    problem,
                }),
            }
        }
    }
    (keys, warnings)
}
