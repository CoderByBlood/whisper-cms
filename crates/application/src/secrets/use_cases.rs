//! The use cases of the secrets store. Each runs in a `whisper.secrets.operation` span and counts
//! itself in `whisper.secrets.operations`; neither ever holds a value (research R11, FR-019).

use domain::configuration::{EnvironmentName, InvalidValue};
use domain::notice::{NoticeSecret, NoticeSender};
use domain::proof::ProofKey;
use domain::secrets::{ProtectionKey, SecretName, SecretRecord, SecretValue, Secrets};
use jiff::Timestamp;
use tracing::Span;

use super::{KeySource, SecretsError, SecretsStore};
use crate::telemetry::catalogue::SECRETS_OPERATIONS;
use crate::telemetry::{Label, Metrics};

/// The components that may read secret values: the one reviewed list (FR-012). Adding a reader
/// is a visible change to this type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrustedReader {
    /// Authenticates to the site's Git remote (feature 07).
    GitRemote,
    /// Signs commits on the instance's behalf (feature 45).
    CommitSigner,
    /// Authenticates to model providers (the agent features).
    ModelGateway,
    /// Keeps the certificate that the server obtains by itself (feature 19).
    CertificateKeeper,
    /// Checks the proofs of requests to endpoints of plugins (feature 27). No plugin is given a secret.
    EndpointProofs,
    /// Adds the keys of services to the calls of plugins (feature 28). No plugin is given a secret.
    ServiceKeys,
    /// Tells the proxy that the server reaches others through who the server is (feature 28).
    OutboundProxy,
    /// Checks the notices of the host of the repository (feature 39).
    Notices,
}

impl TrustedReader {
    /// The reader's name, as telemetry records it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::GitRemote => "git_remote",
            Self::CommitSigner => "commit_signer",
            Self::ModelGateway => "model_gateway",
            Self::CertificateKeeper => "certificate_keeper",
            Self::EndpointProofs => "endpoint_proofs",
            Self::ServiceKeys => "service_keys",
            Self::OutboundProxy => "outbound_proxy",
            Self::Notices => "notices",
        }
    }
}

/// A value to store: `name` for the environment named `environment`, set at `now`.
#[derive(Debug)]
pub struct NewSecret<'a> {
    /// The environment's name, as the operator gave it.
    pub environment: &'a str,
    /// The secret's name.
    pub name: SecretName,
    /// Its value.
    pub value: SecretValue,
    /// When it is set.
    pub now: Timestamp,
}

/// Stores `secret`, replacing any value its name had in its environment. The environment must be
/// one of the site's `environments`. On the first write with the platform
/// key source, the protection key is created.
///
/// # Errors
///
/// [`SecretsError::Reserved`] for a name that only the server writes; [`SecretsError::Unfit`] for a secret of
/// notices that could be guessed;
/// [`SecretsError::UnknownEnvironment`] for an environment the site does not define;
/// [`SecretsError::Full`] when the store holds the most secrets it may; or the errors of
/// [`KeySource`] and [`SecretsStore`]. Nothing is written unless the whole change succeeds.
pub fn set_secret(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    environments: SiteEnvironments<'_>,
    secret: NewSecret<'_>,
) -> Result<(), SecretsError> {
    let NewSecret {
        environment,
        name,
        value,
        now,
    } = secret;
    let span = operation_span("set", Some(environment), Some(&name), None);
    let _entered = span.enter();
    let result = site_environment(environments, environment).and_then(|environment| {
        if name == SecretName::automatic_certificate() {
            Err(SecretsError::Reserved { name })
        } else {
            let fits = if name == SecretName::notice() {
                NoticeSecret::check(&value)
            } else {
                Ok(())
            };
            { fits.map_err(|reason| unfit(name.clone(), reason)) }
                .and_then(|()| put(store, keys, environment, name, value, now))
        }
    });
    finish(metrics, &span, "set", result.as_ref().err());
    result
}

/// Stores what the server keeps of the certificates it obtains by itself, `value`, for
/// `environment`, as [`set_secret`] does for an operator.
///
/// # Errors
///
/// Those of [`set_secret`], apart from those about names.
pub fn keep_certificate(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    environment: &EnvironmentName,
    value: SecretValue,
    now: Timestamp,
) -> Result<(), SecretsError> {
    let name = SecretName::automatic_certificate();
    let reader = Some(TrustedReader::CertificateKeeper);
    let span = operation_span("set", Some(environment.as_str()), Some(&name), reader);
    let _entered = span.enter();
    let result = put(store, keys, environment.clone(), name, value, now);
    finish(metrics, &span, "set", result.as_ref().err());
    result
}

/// Writes one secret.
fn put(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    environment: EnvironmentName,
    name: SecretName,
    value: SecretValue,
    now: Timestamp,
) -> Result<(), SecretsError> {
    existing_or_new_key(store, keys).and_then(|key| {
        store.update(&key, &key, |secrets| {
            secrets
                .set(environment, name, value, now)
                .map_err(|_| SecretsError::Full { max: Secrets::MAX })
        })
    })
}

/// What is stored, sorted by name and then environment, without any value. Empty when no store
/// exists, even when there is no key yet.
///
/// # Errors
///
/// The errors of [`KeySource::key`] and [`SecretsStore::load`].
pub fn list_secrets(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
) -> Result<Vec<SecretRecord>, SecretsError> {
    let span = operation_span("list", None, None, None);
    let _entered = span.enter();
    let result = store.exists().and_then(|exists| {
        if exists {
            let key = current_key(store, keys)?;
            store.load(&key).map(|secrets| secrets.records())
        } else {
            Ok(Vec::new())
        }
    });
    finish(metrics, &span, "list", result.as_ref().err());
    result
}

/// Removes `name` from `environment`.
///
/// # Errors
///
/// [`SecretsError::Missing`] when it is not stored, or the errors of [`KeySource::key`] and
/// [`SecretsStore::update`]. Nothing is written unless the whole change succeeds.
pub fn remove_secret(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    environment: &EnvironmentName,
    name: &SecretName,
) -> Result<(), SecretsError> {
    let span = operation_span("remove", Some(environment.as_str()), Some(name), None);
    let _entered = span.enter();
    let missing = || SecretsError::Missing {
        environment: environment.clone(),
        name: name.clone(),
    };
    let result = store.exists().and_then(|exists| {
        if !exists {
            return Err(missing());
        }
        let key = current_key(store, keys)?;
        store.update(&key, &key, |secrets| {
            if secrets.remove(environment, name) {
                Ok(())
            } else {
                Err(missing())
            }
        })
    });
    finish(metrics, &span, "remove", result.as_ref().err());
    result
}

/// The value of `name` for `environment`, for `reader`. Reads never fall back to another
/// environment (FR-009). The reader is recorded; the value never is.
///
/// # Errors
///
/// [`SecretsError::Missing`], naming only the secret and the environment (FR-014), or the errors
/// of [`KeySource::key`] and [`SecretsStore::load`].
pub fn read_secret(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    reader: TrustedReader,
    environment: &EnvironmentName,
    name: &SecretName,
) -> Result<SecretValue, SecretsError> {
    let span = operation_span("read", Some(environment.as_str()), Some(name), Some(reader));
    let _entered = span.enter();
    let result = store
        .exists()
        .and_then(|exists| {
            if exists {
                let key = current_key(store, keys)?;
                store
                    .load(&key)
                    .map(|secrets| secrets.take(environment, name))
            } else {
                Ok(None)
            }
        })
        .and_then(|value| {
            value.ok_or_else(|| SecretsError::Missing {
                environment: environment.clone(),
                name: name.clone(),
            })
        });
    finish(metrics, &span, "read", result.as_ref().err());
    result
}

/// What checks the notices that `sender` sends to the server of `environment`.
///
/// # Errors
///
/// Those of [`read_secret`], and [`SecretsError::Unfit`] for a secret that could be guessed.
pub fn notice_key(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    environment: &EnvironmentName,
    sender: NoticeSender,
) -> Result<ProofKey, SecretsError> {
    let name = SecretName::notice();
    let reader = TrustedReader::Notices;
    read_secret(store, keys, metrics, reader, environment, &name).and_then(|value| {
        NoticeSecret::new(value)
            .and_then(|secret| secret.key(sender))
            .map_err(|reason| unfit(name, reason))
    })
}

const fn unfit(name: SecretName, reason: InvalidValue) -> SecretsError {
    SecretsError::Unfit { name, reason }
}

/// Re-seals the store with a new protection key, without changing any secret; afterwards the old
/// key no longer opens it (FR-020). With `new`, the store is sealed with that key, which the
/// operator then puts where the settings say. Without it, the key source generates one: it is
/// saved as pending, the store is re-sealed, and only then is it made current, so a crash at any
/// point leaves a store that a saved key opens.
///
/// # Errors
///
/// [`SecretsError::KeyNotReplaceable`] without `new` for a file or variable key source, or the
/// errors of [`KeySource`] and [`SecretsStore::update`].
pub fn rekey(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    new: Option<ProtectionKey>,
) -> Result<(), SecretsError> {
    let span = operation_span("rekey", None, None, None);
    let _entered = span.enter();
    // Combinators rather than `?`, so every error path shares the success path's regions.
    let result = store
        .exists()
        .and_then(|exists| exists.then(|| current_key(store, keys)).transpose())
        .and_then(|old| {
            let staged = new.is_none();
            new.map_or_else(|| keys.stage_new(), Ok)
                .map(|new| (old, new, staged))
        })
        .and_then(|(old, new, staged)| {
            store
                .update(old.as_ref().unwrap_or(&new), &new, |_| Ok(()))
                .map(|()| staged)
        })
        .and_then(|staged| if staged { keys.promote() } else { Ok(()) });
    finish(metrics, &span, "rekey", result.as_ref().err());
    result
}

/// The environments a secret may be stored for (spec FR-016b).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteEnvironments<'a> {
    /// The environments the site's `site.toml` defines.
    Defined(&'a [EnvironmentName]),
    /// No repository exists yet, so none is known: any valid name is accepted, and none is the
    /// default.
    Unknown,
}

impl SiteEnvironments<'_> {
    /// The environment to use when none is named: the site's only one, if it defines exactly
    /// one.
    #[must_use]
    pub const fn only(&self) -> Option<&EnvironmentName> {
        match self {
            Self::Defined([only]) => Some(only),
            _ => None,
        }
    }
}

/// The environment named `name`, if `environments` accepts it.
///
/// # Errors
///
/// [`SecretsError::UnknownEnvironment`], naming the environments the site defines, or, when no
/// environment is known yet, [`SecretsError::InvalidEnvironment`] for a name that is not valid.
pub fn site_environment(
    environments: SiteEnvironments<'_>,
    name: &str,
) -> Result<EnvironmentName, SecretsError> {
    match environments {
        SiteEnvironments::Defined(defined) => defined
            .iter()
            .find(|environment| environment.as_str() == name)
            .cloned()
            .ok_or_else(|| SecretsError::UnknownEnvironment {
                environment: name.to_owned(),
                defined: defined.to_vec(),
            }),
        SiteEnvironments::Unknown => {
            EnvironmentName::new(name).map_err(|reason| SecretsError::InvalidEnvironment {
                environment: name.to_owned(),
                reason,
            })
        }
    }
}

/// The key that opens the existing store, or a new key when there is no store yet.
pub(crate) fn existing_or_new_key(
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<ProtectionKey, SecretsError> {
    // Written without a branch for the error, which only some platforms can provoke through the
    // binary (a store path through a file is an error on Unix and simply missing on Windows).
    store.exists().and_then(|exists| {
        if exists {
            current_key(store, keys)
        } else {
            keys.key_or_create()
        }
    })
}

/// The key that opens the existing store. When the current key does not, but a pending key from
/// an interrupted re-key does, that re-key is finished and the pending key returned.
fn current_key(
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<ProtectionKey, SecretsError> {
    let key = keys.key()?;
    if store.check_key(&key)? {
        return Ok(key);
    }
    // Combinators rather than `?`: the pending key's failures share the paths tests reach.
    keys.pending()
        .and_then(|pending| {
            pending.map_or(Ok(None), |pending| {
                store
                    .check_key(&pending)
                    .map(|opens| opens.then_some(pending))
            })
        })
        .and_then(|pending| pending.ok_or(SecretsError::WrongKey))
        .and_then(|pending| {
            keys.promote().map(|()| {
                tracing::info!("finished an interrupted re-key of the secrets store");
                pending
            })
        })
}

/// The span of one operation. Names and environments are not secret; values never appear.
fn operation_span(
    operation: &'static str,
    environment: Option<&str>,
    name: Option<&SecretName>,
    reader: Option<TrustedReader>,
) -> Span {
    tracing::info_span!(
        "whisper.secrets.operation",
        operation,
        environment,
        name = name.map(SecretName::as_str),
        reader = reader.map(TrustedReader::as_str),
        outcome = tracing::field::Empty,
    )
}

/// Records the outcome of `operation` on `span` and in `whisper.secrets.operations`.
fn finish(
    metrics: &impl Metrics,
    span: &Span,
    operation: &'static str,
    error: Option<&SecretsError>,
) {
    let outcome = error.map_or("success", SecretsError::kind);
    span.record("outcome", outcome);
    metrics.add(
        &SECRETS_OPERATIONS,
        1,
        &[
            Label::new("operation", operation),
            Label::new("outcome", outcome),
        ],
    );
}
