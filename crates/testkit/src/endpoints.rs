//! Endpoints of plugins as a server has them, without a package.

use std::collections::BTreeMap;

use application::extensions::{Registered, take_secrets};
use application::secrets::SecretsError;
use domain::endpoint::{Endpoint, EndpointName, EndpointTable, Endpoints, WrittenEndpoint};
use domain::policy::ExtensionId;
use domain::secrets::SecretValue;

/// The endpoints `all`, each with its name, of `plugin`, whose proofs all have this `secret`. Without
/// one, those that need a proof cannot be asked. `None` when a manifest could not have them.
#[must_use]
pub fn registered(
    plugin: &str,
    all: &[(&str, WrittenEndpoint<'_>)],
    secret: Option<&str>,
) -> Option<Registered> {
    let read = |(name, written): &(&str, WrittenEndpoint<'_>)| {
        let name = EndpointName::new(name).ok()?;
        Some((name, Endpoint::read(written).ok()?))
    };
    let all: Option<BTreeMap<_, _>> = all.iter().map(read).collect();
    let endpoints = Endpoints::new(all?).ok()?;
    let table = EndpointTable::new([(ExtensionId::parse(plugin).ok()?, endpoints)]);
    let (keys, _) = take_secrets(&table, |_| {
        let value = secret.map(|secret| SecretValue::new(secret.as_bytes().to_vec()));
        value.and_then(Result::ok).ok_or(SecretsError::WrongKey)
    });
    Some(Registered::new(table, keys))
}
