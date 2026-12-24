//! How a server reaches its visitors: encrypted, through a proxy that encrypts, or not beyond its own
//! machine (specs/019-ingress-controller research R13). There is no way that serves the site to
//! others in plain text.

use std::net::SocketAddr;
use std::path::PathBuf;

use crate::configuration::{BaseAddress, InvalidValue, ServerSettings};
use crate::ingress::TrustedProxies;

/// The most host names that may lead to a site besides its own.
pub const MAX_ADDITIONAL_HOSTS: usize = 99;

/// The most characters of a host name.
const MAX_HOST: usize = 253;

/// The most characters between two dots of a host name.
const MAX_LABEL: usize = 63;

/// The port of `https://` addresses that name none.
const HTTPS_PORT: u16 = 443;

/// The port of `http://` addresses that name none.
const HTTP_PORT: u16 = 80;

/// A DNS name, in lower case, such as `www.example.com`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HostName(String);

impl HostName {
    /// Checks a host name. One with other letters than ASCII is changed to the form that DNS uses.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], and [`InvalidValue::Malformed`] for an IP address, for a pattern such as
    /// `*.example.com`, and for anything else that is not a name.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        if value.is_empty() {
            return Err(InvalidValue::Empty);
        }
        match url::Host::parse(value) {
            Ok(url::Host::Domain(name)) if is_name(&name) => Ok(Self(name)),
            _ => Err(InvalidValue::Malformed {
                reason: "must be a host name, such as `www.example.com`, without scheme, port, or \
                         `*`",
            }),
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Whether `name` has the form of a name in DNS.
pub(crate) fn is_name(name: &str) -> bool {
    name.len() <= MAX_HOST
        && name.split('.').all(|label| {
            (1..=MAX_LABEL).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
}

/// The address of a certificate authority's directory: `https://` without a user name or password.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AuthorityAddress(String);

impl Default for AuthorityAddress {
    /// That of Let's Encrypt.
    fn default() -> Self {
        Self("https://acme-v02.api.letsencrypt.org/directory".to_owned())
    }
}

impl AuthorityAddress {
    /// Checks the address of an authority.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Scheme`] for another scheme than `https`, [`InvalidValue::Credentials`], and
    /// [`InvalidValue::Malformed`] for what is no address.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let address = url::Url::parse(value).map_err(|_| InvalidValue::Malformed {
            reason: "must be the address of an ACME directory, such as \
                     `https://acme.example.com/directory`",
        })?;
        if address.scheme() != "https" {
            Err(InvalidValue::Scheme {
                allowed: &["https"],
            })
        } else if !address.username().is_empty() || address.password().is_some() {
            Err(InvalidValue::Credentials)
        } else {
            Ok(Self(address.into()))
        }
    }

    /// The address.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An e-mail address at which a certificate authority may reach the operator.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ContactAddress(String);

impl ContactAddress {
    /// Checks the form of an e-mail address.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] when it is not a name, `@`, and a host name.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let well_formed = value.split_once('@').is_some_and(|(name, host)| {
            !name.is_empty()
                && name.len() <= 64
                && name
                    .chars()
                    .all(|c| c.is_ascii_graphic() && !matches!(c, ':' | ',' | '?' | '%' | '&'))
                && HostName::parse(host).is_ok()
        });
        if well_formed {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must be an e-mail address, such as `admin@example.com`",
            })
        }
    }

    /// The address.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where a server's certificate comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CertificateSource {
    /// The operator's own, in PEM files.
    Own {
        /// The certificate, followed by those that lead to its authority.
        chain: PathBuf,
        /// Its key.
        key: PathBuf,
    },
    /// One that the server obtains and renews by itself. The operator has accepted the authority's
    /// terms, or there would be none of these.
    Automatic(AutomaticCertificate),
}

/// What a server goes by when it obtains certificates.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AutomaticCertificate {
    /// Where the authority may reach the operator.
    pub contact: Option<ContactAddress>,
    /// The authority.
    pub authority: AuthorityAddress,
    /// A PEM file with the only root that the authority itself is trusted by; `None` for those of the
    /// platform.
    pub authority_root: Option<PathBuf>,
}

/// Where a server answers in plain HTTP beside HTTPS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HttpListen {
    /// At port 80 of the address it listens on when that is port 443, and otherwise nowhere.
    #[default]
    Default,
    /// Nowhere.
    Off,
    /// There.
    At(SocketAddr),
}

/// What a host name is to a site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostRole {
    /// The one of its base address.
    Site,
    /// One whose visitors are sent to the base address.
    Additional,
    /// Not one of its names.
    Unknown,
}

/// The host names that lead to a site.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteHosts {
    site: String,
    additional: Vec<HostName>,
}

impl SiteHosts {
    /// The host of `base`, and the `additional` ones.
    #[must_use]
    pub fn new(base: &BaseAddress, additional: Vec<HostName>) -> Self {
        Self {
            site: base.host().to_owned(),
            additional,
        }
    }

    /// What `host` is, which has no port. Letter case makes no difference, nor does a `.` at the end.
    #[must_use]
    pub fn role(&self, host: &str) -> HostRole {
        let host = host.strip_suffix('.').unwrap_or(host);
        if host.eq_ignore_ascii_case(&self.site) {
            HostRole::Site
        } else if self
            .additional
            .iter()
            .any(|name| host.eq_ignore_ascii_case(name.as_str()))
        {
            HostRole::Additional
        } else {
            HostRole::Unknown
        }
    }

    /// All of them, the base address's first, without the brackets of an IPv6 address.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.site.trim_matches(['[', ']']))
            .chain(self.additional.iter().map(HostName::as_str))
    }
}

/// An address that only the same machine can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopbackAddress(SocketAddr);

impl LoopbackAddress {
    /// `address`, when only the same machine can reach it.
    #[must_use]
    pub fn new(address: SocketAddr) -> Option<Self> {
        address
            .ip()
            .to_canonical()
            .is_loopback()
            .then_some(Self(address))
    }

    /// The address.
    #[must_use]
    pub const fn get(self) -> SocketAddr {
        self.0
    }
}

/// How a server reaches its visitors. None of these serves the site in plain text to other machines
/// than proxies that encrypt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ServingWay {
    /// In plain HTTP, for the same machine only.
    SameMachine {
        /// Where it listens.
        listen: LoopbackAddress,
    },
    /// Over HTTPS.
    Encrypted {
        /// Where it listens.
        listen: SocketAddr,
        /// Where it sends visitors from plain HTTP to HTTPS.
        http_listen: Option<SocketAddr>,
        /// The certificate.
        source: CertificateSource,
        /// The names it serves.
        hosts: SiteHosts,
    },
    /// In plain HTTP, for proxies that encrypt, and for the same machine.
    BehindProxy {
        /// Where it listens.
        listen: SocketAddr,
        /// The proxies.
        proxies: TrustedProxies,
    },
}

/// Why settings describe no way to serve. Each message says how to go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WayProblem {
    /// Other machines could ask for the site in plain text.
    #[error(
        "other machines can reach {listen}, and nothing encrypts what they are sent. Choose one: let \
         the server obtain a certificate by itself, with `accept_terms = true` under \
         `[server.automatic_certificate]`; name your own with `chain` and `key` under \
         `[server.certificate]`; set `server.behind_proxy = true` when a proxy encrypts for \
         visitors; or listen for this machine only, such as at `127.0.0.1:8080`"
    )]
    Unencrypted {
        /// Where it would listen.
        listen: SocketAddr,
    },
    /// Visitors would be led to the unencrypted address.
    #[error(
        "`site.base_address` starts with `http://`, so every link would lead visitors to the \
         unencrypted address; change it to `https://` in site.toml"
    )]
    BaseAddressInsecure,
    /// Both a certificate and a proxy encrypt.
    #[error(
        "`server.behind_proxy` says that a proxy encrypts, and the settings name a certificate too; \
         remove one of them"
    )]
    ProxyAndCertificate,
    /// No authority gives a certificate for the base address.
    #[error(
        "no authority gives a certificate for the host of `site.base_address`, which must be a \
         public name such as `example.com`; change it, or name your own certificate under \
         `[server.certificate]`"
    )]
    HostNotNameable,
    /// A setting that does nothing without a certificate.
    #[error("`{setting}` has no effect without a certificate; remove it")]
    NoEffect {
        /// The setting.
        setting: &'static str,
    },
    /// One address for both ports.
    #[error("`server.http_listen` and `server.listen` are the same address; give them two ports")]
    SamePort,
    /// An additional host that is the base address's.
    #[error("`server.additional_hosts` names the host of `site.base_address`; remove it there")]
    HostTwice,
}

impl WayProblem {
    /// A short name that does not change.
    #[must_use]
    pub const fn kind(self) -> &'static str {
        match self {
            Self::Unencrypted { .. } => "unencrypted",
            Self::BaseAddressInsecure => "base_address_insecure",
            Self::ProxyAndCertificate => "proxy_and_certificate",
            Self::HostNotNameable => "host_not_nameable",
            Self::NoEffect { .. } => "no_effect",
            Self::SamePort => "same_port",
            Self::HostTwice => "host_twice",
        }
    }
}

impl ServingWay {
    /// The one way that `settings` describe for a site at `base`.
    ///
    /// # Errors
    ///
    /// Every [`WayProblem`] there is, at least one.
    pub fn of(settings: &ServerSettings, base: &BaseAddress) -> Result<Self, Vec<WayProblem>> {
        let listen = settings.listen;
        let loopback = LoopbackAddress::new(listen);
        let hosts = SiteHosts::new(base, settings.additional_hosts.clone());
        let problems = problems(settings, base, loopback.is_some());
        if !problems.is_empty() {
            return Err(problems);
        }
        Ok(match (&settings.certificate, loopback) {
            (Some(source), _) => Self::Encrypted {
                listen,
                http_listen: http_listen(settings),
                source: source.clone(),
                hosts,
            },
            (None, Some(listen)) => Self::SameMachine { listen },
            (None, None) => Self::BehindProxy {
                listen,
                proxies: settings.trusted_proxies.clone(),
            },
        })
    }
}

/// Where `settings`, which name a certificate, have plain HTTP answered.
fn http_listen(settings: &ServerSettings) -> Option<SocketAddr> {
    match settings.http_listen {
        HttpListen::At(address) => Some(address),
        HttpListen::Default if settings.listen.port() == HTTPS_PORT => {
            Some(SocketAddr::new(settings.listen.ip(), HTTP_PORT))
        }
        HttpListen::Default | HttpListen::Off => None,
    }
}

/// What is wrong with `settings` for a site at `base`.
fn problems(settings: &ServerSettings, base: &BaseAddress, loopback: bool) -> Vec<WayProblem> {
    let encrypts = settings.certificate.is_some();
    let automatic = matches!(settings.certificate, Some(CertificateSource::Automatic(_)));
    let http = settings.http_listen;
    let own = SiteHosts::new(base, Vec::new());
    [
        (!encrypts && !settings.behind_proxy && !loopback).then_some(WayProblem::Unencrypted {
            listen: settings.listen,
        }),
        ((encrypts || !loopback) && !base.is_encrypted())
            .then_some(WayProblem::BaseAddressInsecure),
        (encrypts && settings.behind_proxy).then_some(WayProblem::ProxyAndCertificate),
        (automatic && !is_public(base.host())).then_some(WayProblem::HostNotNameable),
        (!encrypts && matches!(http, HttpListen::At(_))).then_some(WayProblem::NoEffect {
            setting: "server.http_listen",
        }),
        (!encrypts && !settings.additional_hosts.is_empty()).then_some(WayProblem::NoEffect {
            setting: "server.additional_hosts",
        }),
        (encrypts && settings.listen.port() != 0 && http == HttpListen::At(settings.listen))
            .then_some(WayProblem::SamePort),
        settings
            .additional_hosts
            .iter()
            .any(|host| own.role(host.as_str()) == HostRole::Site)
            .then_some(WayProblem::HostTwice),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Whether an authority may give a certificate for `host`: a name with a dot, and no IP address.
fn is_public(host: &str) -> bool {
    host.contains('.') && HostName::parse(host).is_ok()
}
