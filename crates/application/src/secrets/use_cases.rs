//! The use cases of the secrets store. Each runs in a `whisper.secrets.operation` span and counts
//! itself in `whisper.secrets.operations`; neither ever holds a value (research R11, FR-019).

use domain::configuration::{EnvironmentName, InvalidValue};
use domain::notice::{NoticeSecret, NoticeSender};
use domain::proof::ProofKey;
use domain::secrets::{ProtectionKey, SecretName, SecretRecord, SecretValue, Secrets, StoreId};
use jiff::Timestamp;
use tracing::Span;

use super::{KeySource, NewKey, SecretsError, SecretsStore, StoreHead};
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
/// one of the site's `environments`. Returns where the protection key was made, if this is the first secret and
/// the operator gives no key of their own: nothing opens the store without it.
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
) -> Result<Option<String>, SecretsError> {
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
/// `environment`, as [`set_secret`] does for an operator. Returns where the protection key was made, if it was.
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
) -> Result<Option<String>, SecretsError> {
    let name = SecretName::automatic_certificate();
    let reader = Some(TrustedReader::CertificateKeeper);
    let span = operation_span("set", Some(environment.as_str()), Some(&name), reader);
    let _entered = span.enter();
    let result = put(store, keys, environment.clone(), name, value, now);
    finish(metrics, &span, "set", result.as_ref().err());
    result
}

/// Writes one secret. Returns where a key was made for it.
fn put(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    environment: EnvironmentName,
    name: SecretName,
    value: SecretValue,
    now: Timestamp,
) -> Result<Option<String>, SecretsError> {
    store.lock().and_then(|lock| {
        open_or_make(store, keys).and_then(|mut held| {
            held.secrets
                .set(environment, name, value, now)
                .map_err(|_| SecretsError::Full { max: Secrets::MAX })
                .and_then(|()| store.save(&lock, held.id, &held.key, &held.secrets))
                .map(|()| held.made)
        })
    })
}

/// Makes sure that there is a store and a key that opens it, so that something can be kept. Returns where the
/// key was made, if it was.
///
/// # Errors
///
/// The errors of [`KeySource`] and [`SecretsStore`].
pub fn ready_store(
    store: &impl SecretsStore,
    keys: &impl KeySource,
) -> Result<Option<String>, SecretsError> {
    store.lock().and_then(|lock| {
        open_or_make(store, keys).and_then(|held| {
            let save = if held.new {
                store.save(&lock, held.id, &held.key, &held.secrets)
            } else {
                Ok(())
            };
            save.map(|()| held.made)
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
    let result = read_all(store, keys).map(|secrets| secrets.records());
    finish(metrics, &span, "list", result.as_ref().err());
    result
}

/// Removes `name` from `environment`.
///
/// # Errors
///
/// [`SecretsError::Missing`] when it is not stored, or the errors of [`KeySource::key`] and
/// [`SecretsStore`]. Nothing is written unless the whole change succeeds.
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
    // Without a store nothing is locked, as that would make its folder.
    let result = store
        .head()
        .and_then(|head| head.ok_or_else(missing))
        .and_then(|_| store.lock())
        .and_then(|lock| {
            open(store, keys)
                .and_then(|held| held.ok_or_else(missing))
                .and_then(|mut held| {
                    if held.secrets.remove(environment, name) {
                        store.save(&lock, held.id, &held.key, &held.secrets)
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
    let result = read_all(store, keys)
        .map(|secrets| secrets.take(environment, name))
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

/// Seals the store with a new protection key, without changing any secret; afterwards the old key no longer
/// opens it (FR-020). With `new`, the store is sealed with that key, which the operator then puts where the
/// settings say. Without it, a new key is made and kept as pending, the store is sealed with it, and only then
/// does it take the place of the old one, so a crash at any point leaves a store that a kept key opens. Returns
/// where that key is.
///
/// # Errors
///
/// [`SecretsError::KeyNotReplaceable`] without `new` when the operator keeps the key, or the errors of
/// [`KeySource`] and [`SecretsStore`].
pub fn rekey(
    store: &impl SecretsStore,
    keys: &impl KeySource,
    metrics: &impl Metrics,
    new: Option<ProtectionKey>,
) -> Result<Option<String>, SecretsError> {
    let span = operation_span("rekey", None, None, None);
    let _entered = span.enter();
    // Combinators rather than `?`, so every error path shares the success path's regions.
    let result = store.lock().and_then(|lock| {
        open(store, keys)
            .map(|held| {
                held.map_or_else(
                    || (store.new_id(), Secrets::default()),
                    |held| (held.id, held.secrets),
                )
            })
            .and_then(|(id, secrets)| {
                new.map_or_else(|| keys.stage(id), |key| Ok(NewKey { key, place: None }))
                    .and_then(|new| {
                        store
                            .save(&lock, id, &new.key, &secrets)
                            .map(|()| new.place)
                    })
                    .and_then(|place| match place {
                        Some(place) => keys.promote(id).map(|()| Some(place)),
                        None => Ok(None),
                    })
            })
    });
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

/// A store that is open, for who holds its lock.
struct Held {
    /// Its ID; a new one for a store that has none yet.
    id: StoreId,
    /// The key that opens it.
    key: ProtectionKey,
    /// What it holds.
    secrets: Secrets,
    /// Whether there is no store yet.
    new: bool,
    /// Where its key was made, if it was made now.
    made: Option<String>,
}

/// A key that opens a store.
enum Fitting {
    /// The current one.
    Current(ProtectionKey),
    /// The pending one of this store, as a change of the key was interrupted.
    Pending(ProtectionKey, StoreId),
}

/// The key that opens the store with this `head`. When the current one does not, or is missing, but the pending
/// one of an interrupted change does, it is that one.
fn fitting(head: StoreHead, keys: &impl KeySource) -> Result<Fitting, SecretsError> {
    let current = keys.key(head.id).and_then(|key| {
        if head.check.matches(&key) {
            Ok(key)
        } else {
            Err(SecretsError::WrongKey)
        }
    });
    current.map(Fitting::Current).or_else(|error| {
        head.id
            .and_then(|id| {
                let pending = keys.pending(id).ok().flatten();
                pending.map(|key| (key, id))
            })
            .filter(|(key, _)| head.check.matches(key))
            .map(|(key, id)| Fitting::Pending(key, id))
            .ok_or(error)
    })
}

/// Opens the store, for who holds its lock, and finishes an interrupted change of its key. `None` when there is
/// no store.
fn open(store: &impl SecretsStore, keys: &impl KeySource) -> Result<Option<Held>, SecretsError> {
    store.head().and_then(|head| {
        head.map(|head| {
            fitting(head, keys)
                .and_then(|fitting| match fitting {
                    Fitting::Current(key) => Ok(key),
                    Fitting::Pending(key, id) => keys.promote(id).map(|()| {
                        tracing::info!("finished an interrupted re-key of the secrets store");
                        key
                    }),
                })
                .and_then(|key| store.load(&key).map(|secrets| (key, secrets)))
                .map(|(key, secrets)| Held {
                    id: head.id.unwrap_or_else(|| store.new_id()),
                    key,
                    secrets,
                    new: false,
                    made: None,
                })
        })
        .transpose()
    })
}

/// Opens the store, or makes an ID and a key for a new one, for who holds its lock.
fn open_or_make(store: &impl SecretsStore, keys: &impl KeySource) -> Result<Held, SecretsError> {
    open(store, keys).and_then(|held| {
        held.map_or_else(
            || {
                let id = store.new_id();
                keys.create(id).map(|NewKey { key, place }| Held {
                    id,
                    key,
                    secrets: Secrets::default(),
                    new: true,
                    made: place,
                })
            },
            Ok,
        )
    })
}

/// Everything in the store, without its lock; nothing when there is no store. When no key fits, store and keys are
/// looked at once more, as a change of the key may have ended between the two looks.
fn read_all(store: &impl SecretsStore, keys: &impl KeySource) -> Result<Secrets, SecretsError> {
    look(store, keys).or_else(|error| match error {
        SecretsError::WrongKey | SecretsError::KeyUnavailable { .. } => look(store, keys),
        error => Err(error),
    })
}

/// One look at the store and its keys.
fn look(store: &impl SecretsStore, keys: &impl KeySource) -> Result<Secrets, SecretsError> {
    store.head().and_then(|head| {
        head.map_or_else(
            || Ok(Secrets::default()),
            |head| {
                fitting(head, keys).and_then(|fitting| {
                    let key = match fitting {
                        Fitting::Current(key) => key,
                        Fitting::Pending(key, _) => {
                            finish_change(store, keys);
                            key
                        }
                    };
                    store.load(&key)
                })
            },
        )
    })
}

/// Finishes an interrupted change of the key, if this process may: whoever only reads can go on without.
fn finish_change(store: &impl SecretsStore, keys: &impl KeySource) {
    let finished = store
        .lock()
        .and_then(|lock| open(store, keys).map(|_| drop(lock)));
    if let Err(error) = finished {
        tracing::warn!(%error, "an interrupted re-key of the secrets store could not be finished");
    }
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
