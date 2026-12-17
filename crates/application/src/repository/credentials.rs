//! The remote's token, from the secrets store.

use domain::configuration::EnvironmentName;
use domain::secrets::{SecretName, SecretValue};

use super::{GitError, RemoteCredentials};
use crate::secrets::{KeySource, SecretsError, SecretsStore, TrustedReader, read_secret};
use crate::telemetry::Metrics;

/// Reads [`SecretName::git_remote_token`] for one environment from the secrets store as
/// [`TrustedReader::GitRemote`], only when a remote asks for it (FR-016b, FR-017).
#[derive(Debug)]
pub struct SecretCredentials<'a, S, K, M> {
    store: &'a S,
    keys: &'a K,
    metrics: &'a M,
    environment: Result<EnvironmentName, GitError>,
}

impl<'a, S, K, M> SecretCredentials<'a, S, K, M> {
    /// Credentials read from `store` with `keys` for `environment`, or failing with its error
    /// when a token is needed and no environment could be chosen.
    pub const fn new(
        store: &'a S,
        keys: &'a K,
        metrics: &'a M,
        environment: Result<EnvironmentName, GitError>,
    ) -> Self {
        Self {
            store,
            keys,
            metrics,
            environment,
        }
    }
}

impl<S: SecretsStore, K: KeySource, M: Metrics> RemoteCredentials
    for SecretCredentials<'_, S, K, M>
{
    /// The stored token; `None` when the store or the secret does not exist.
    fn token(&self) -> Result<Option<SecretValue>, GitError> {
        let environment = self.environment.clone()?;
        match read_secret(
            self.store,
            self.keys,
            self.metrics,
            TrustedReader::GitRemote,
            &environment,
            &SecretName::git_remote_token(),
        ) {
            Ok(value) => Ok(Some(value)),
            Err(SecretsError::Missing { .. }) => Ok(None),
            Err(error) => Err(GitError::Credentials(error)),
        }
    }
}
