//! What a manifest declares of the services that a plugin calls (contracts/configuration.md,
//! *Manifest*).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::ServiceHost;
use super::call::{ServiceCall, is_kept};
use crate::configuration::InvalidValue;
use crate::endpoint::HeaderName;
use crate::extension::ShownText;
use crate::policy::ExtensionId;
use crate::proof::SecretLabel;
use crate::secrets::SecretName;

/// The most characters of the name of a user.
const USER: usize = 128;

/// The name of a user, as a manifest writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrittenUser<'a>(pub &'a str);

/// How a service wants its key, as a manifest writes it, before it is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WrittenKey<'a> {
    /// The name of a secret that is sent as `Authorization: Bearer`.
    pub bearer: Option<&'a str>,
    /// The header that has the secret.
    pub header: Option<&'a str>,
    /// The user whose password is the secret.
    pub user: Option<WrittenUser<'a>>,
    /// The name of the secret for a header or a user.
    pub secret: Option<&'a str>,
}

/// A service as a manifest or a project writes it, before it is checked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WrittenService<'a> {
    /// What it is for.
    pub description: Option<&'a str>,
    /// The key that it wants.
    pub key: Option<WrittenKey<'a>>,
    /// Whether endpoints wait for it.
    pub waits: bool,
}

/// A field of a service in a manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ServiceField {
    /// `description`.
    Description,
    /// `key`.
    Key,
    /// `wait`.
    Wait,
}

impl ServiceField {
    /// Every field, in the order in which a manifest is written.
    pub const ALL: [Self; 3] = [Self::Description, Self::Key, Self::Wait];

    /// Its key.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Description => "description",
            Self::Key => "key",
            Self::Wait => "wait",
        }
    }
}

/// Why a service cannot be declared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServiceProblem {
    /// Where.
    pub at: ServiceField,
    /// What is wrong.
    pub error: InvalidValue,
}

impl fmt::Display for ServiceProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` {}", self.at.as_str(), self.error)
    }
}

/// How a key is sent.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyKind {
    /// In `Authorization`, after `Bearer `.
    Bearer,
    /// Alone, in this header.
    Header(HeaderName),
    /// In `Authorization`, as the password of this user.
    User(String),
}

impl KeyKind {
    /// The header that has it, in lower case.
    #[must_use]
    pub fn header(&self) -> &str {
        match self {
            Self::Header(name) => name.as_str(),
            Self::Bearer | Self::User(_) => "authorization",
        }
    }
}

/// The key that a service wants.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyNeed {
    /// How it is sent.
    pub by: KeyKind,
    /// The secret that it is.
    pub secret: SecretLabel,
}

impl fmt::Display for KeyNeed {
    /// The key as a manifest writes it: `{ bearer = "mail" }`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secret = &self.secret;
        match &self.by {
            KeyKind::Bearer => write!(f, "{{ bearer = \"{secret}\" }}"),
            KeyKind::Header(name) => {
                write!(f, "{{ header = \"{name}\", secret = \"{secret}\" }}")
            }
            // Visible ASCII is escaped in JSON as in TOML.
            KeyKind::User(name) => {
                let name = serde_json::Value::from(name.as_str());
                write!(f, "{{ user = {name}, secret = \"{secret}\" }}")
            }
        }
    }
}

/// A service that a plugin declares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Service {
    description: Option<ShownText>,
    key: Option<KeyNeed>,
    waits: bool,
}

impl Service {
    /// Checks a service.
    ///
    /// ```
    /// use domain::service::{Service, WrittenKey, WrittenService};
    ///
    /// let written = WrittenService {
    ///     key: Some(WrittenKey { bearer: Some("mail"), ..WrittenKey::default() }),
    ///     ..WrittenService::default()
    /// };
    /// assert!(Service::read(&written).is_ok_and(|service| service.key().is_some()));
    /// ```
    ///
    /// # Errors
    ///
    /// Every problem, at most one of each field, in the order of [`ServiceField::ALL`]: a
    /// description that cannot be shown, and a key that is not sent in exactly one way, whose secret
    /// or user has no right name, or that would be in a header that WhisperCMS sets itself.
    pub fn read(written: &WrittenService<'_>) -> Result<Self, Vec<ServiceProblem>> {
        let problem = |at| move |error| ServiceProblem { at, error };
        let description = written
            .description
            .map(|text| ShownText::new(text, ShownText::DESCRIPTION))
            .transpose()
            .map_err(problem(ServiceField::Description));
        let key = written.key.map(need).transpose();
        let key = key.map_err(problem(ServiceField::Key));
        match (description, key) {
            (Ok(description), Ok(key)) => Ok(Self {
                description,
                key,
                waits: written.waits,
            }),
            (description, key) => Err([description.err(), key.err()]
                .into_iter()
                .flatten()
                .collect()),
        }
    }

    /// What it is for, for people.
    #[must_use]
    pub const fn description(&self) -> Option<&ShownText> {
        self.description.as_ref()
    }

    /// The key that it wants.
    #[must_use]
    pub const fn key(&self) -> Option<&KeyNeed> {
        self.key.as_ref()
    }

    /// Whether endpoints wait for it.
    #[must_use]
    pub const fn waits(&self) -> bool {
        self.waits
    }

    /// Whether `call` leaves the header of its key alone.
    #[must_use]
    pub fn takes(&self, call: &ServiceCall) -> bool {
        self.key.as_ref().is_none_or(|key| {
            let own = key.by.header();
            call.headers().iter().all(|(name, _)| name.as_str() != own)
        })
    }
}

/// Reads the key that a service wants.
fn need(written: WrittenKey<'_>) -> Result<KeyNeed, InvalidValue> {
    let one_way = InvalidValue::Malformed {
        reason: "must be `{ bearer = \"…\" }`, `{ header = \"…\", secret = \"…\" }`, or \
                 `{ user = \"…\", secret = \"…\" }`, with the name of a secret",
    };
    let WrittenKey {
        bearer,
        header,
        user,
        secret,
    } = written;
    let (by, secret) = match (bearer, header, user, secret) {
        (Some(secret), None, None, None) => (KeyKind::Bearer, secret),
        (None, Some(header), None, Some(secret)) => {
            let header = HeaderName::new(header)?;
            if is_kept(&header) {
                return Err(InvalidValue::Malformed {
                    reason: "must not be sent in a header that WhisperCMS sets itself",
                });
            }
            (KeyKind::Header(header), secret)
        }
        (None, None, Some(WrittenUser(name)), Some(secret)) => {
            let right = |byte: u8| byte.is_ascii_graphic() && byte != b':';
            if !(1..=USER).contains(&name.len()) || !name.bytes().all(right) {
                return Err(InvalidValue::Malformed {
                    reason: "must have a user of 1 to 128 visible ASCII characters without `:`",
                });
            }
            (KeyKind::User(name.to_owned()), secret)
        }
        _ => return Err(one_way),
    };
    SecretLabel::new(secret).map(|secret| KeyNeed { by, secret })
}

/// How a service of a new version of a plugin differs from what was there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ServiceChange {
    /// It is new.
    Added,
    /// It has another key or description, or is waited for or not.
    Changed,
    /// It is gone.
    Removed,
}

impl ServiceChange {
    /// The stable name in reports.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
            Self::Removed => "removed",
        }
    }
}

/// The services of a plugin. The number of each is its place in the order of the hosts, from 0, which
/// WhisperCMS passes to `whispercms_outcome`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Services(BTreeMap<ServiceHost, Service>);

impl Services {
    /// The most services of a plugin.
    pub const MAX: usize = 20;

    /// Checks the services of a plugin together.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`].
    pub fn new(services: BTreeMap<ServiceHost, Service>) -> Result<Self, InvalidValue> {
        if services.len() > Self::MAX {
            Err(InvalidValue::TooMany { max: Self::MAX })
        } else {
            Ok(Self(services))
        }
    }

    /// The services, in the order of their numbers.
    #[must_use]
    pub const fn all(&self) -> &BTreeMap<ServiceHost, Service> {
        &self.0
    }

    /// The number of the service at `host`.
    #[must_use]
    pub fn position(&self, host: &ServiceHost) -> Option<usize> {
        self.0.keys().position(|one| one == host)
    }

    /// How these differ from those of the version `before`, in the order of their hosts.
    #[must_use]
    pub fn changes(&self, before: &Self) -> Vec<(ServiceHost, ServiceChange)> {
        let change = |host: &ServiceHost| match (before.0.get(host), self.0.get(host)) {
            (None, _) => Some(ServiceChange::Added),
            (_, None) => Some(ServiceChange::Removed),
            (Some(old), Some(new)) => (old != new).then_some(ServiceChange::Changed),
        };
        let hosts: BTreeSet<_> = before.0.keys().chain(self.0.keys()).collect();
        let hosts = hosts.into_iter();
        hosts
            .filter_map(|host| Some((host.clone(), change(host)?)))
            .collect()
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The names of the secrets that these services of the plugin `id` need, by what the plugin calls
    /// them.
    ///
    /// # Errors
    ///
    /// The first whose name would be too long, and why, as [`SecretName::of_plugin`].
    pub fn secrets(
        &self,
        id: &ExtensionId,
    ) -> Result<BTreeMap<SecretLabel, SecretName>, (ServiceHost, InvalidValue)> {
        self.0
            .iter()
            .filter_map(|(host, one)| one.key.as_ref().map(|need| (host, &need.secret)))
            .map(|(host, label)| {
                SecretName::of_plugin(id, label)
                    .map(|secret| (label.clone(), secret))
                    .map_err(|error| (host.clone(), error))
            })
            .collect()
    }
}
