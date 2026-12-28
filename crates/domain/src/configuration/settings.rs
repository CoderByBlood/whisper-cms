//! Local instance settings and their values (data-model.md "Local instance settings").

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

use super::outbound::OutboundSettings;
use super::{
    CACHE_DIRECTORY, EnvironmentName, INDEX_DIRECTORY, InvalidValue, OPERATIONS_DIRECTORY,
    REPOSITORY_DIRECTORY, SITE_CONFIGURATION_FILE,
};
use crate::ingress::TrustedProxies;
use crate::notice::NoticeSender;
use crate::repository::CommitId;
use crate::serving_way::{CertificateSource, HostName, HttpListen};

/// The local directory that holds an instance's working copy of the site repository and, in later
/// features, its data stores. Always absolute.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteDirectory(PathBuf);

impl SiteDirectory {
    /// Checks a site directory.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`] for an empty path and [`InvalidValue::NotAbsolute`] for a relative
    /// one.
    pub fn new(path: PathBuf) -> Result<Self, InvalidValue> {
        if path.as_os_str().is_empty() {
            Err(InvalidValue::Empty)
        } else if path.is_absolute() {
            Ok(Self(path))
        } else {
            Err(InvalidValue::NotAbsolute)
        }
    }

    /// The directory.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.0
    }

    /// The working copy of the site repository: `<site directory>/repository`.
    #[must_use]
    pub fn repository(&self) -> PathBuf {
        self.0.join(REPOSITORY_DIRECTORY)
    }

    /// The folder of the derived content index: `<site directory>/index`, beside the repository
    /// and never inside it.
    #[must_use]
    pub fn index(&self) -> PathBuf {
        self.0.join(INDEX_DIRECTORY)
    }

    /// The folder of the former state that a server that starts compares with the present one, for its plugins:
    /// `<site directory>/index/told`. It is derived, and there only for so long.
    #[must_use]
    pub fn former_index(&self) -> PathBuf {
        self.index().join("told")
    }

    /// The folder of what a server has to remember that is not in Git: `<site directory>/ops`. It is authoritative.
    #[must_use]
    pub fn operations(&self) -> PathBuf {
        self.0.join(OPERATIONS_DIRECTORY)
    }

    /// The folder of the media files a server has delivered: `<site directory>/cache/media`. It
    /// holds copies only, and a server empties it when it starts.
    #[must_use]
    pub fn media_cache(&self) -> PathBuf {
        self.0.join(CACHE_DIRECTORY).join("media")
    }

    /// The site configuration file: `<site directory>/repository/site.toml`.
    #[must_use]
    pub fn site_configuration(&self) -> PathBuf {
        self.repository().join(SITE_CONFIGURATION_FILE)
    }
}

/// The address of a remote site repository (research R11): `https://host/path` without a user
/// name or password, `ssh://[user@]host[:port]/path`, or the short SSH form `user@host:path`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RemoteAddress(String);

/// The schemes a remote repository address may use.
const REMOTE_SCHEMES: &[&str] = &["https", "ssh"];

impl RemoteAddress {
    /// Checks a remote repository address.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`]; [`InvalidValue::Insecure`] for `http://` and `git://`;
    /// [`InvalidValue::Scheme`] for any other scheme; [`InvalidValue::Credentials`] for a password,
    /// or a user name in an `https` address; [`InvalidValue::Malformed`] otherwise.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        if value.is_empty() {
            Err(InvalidValue::Empty)
        } else if value.chars().any(|c| c.is_whitespace() || c.is_control()) {
            Err(InvalidValue::Malformed {
                reason: "must not contain spaces or control characters",
            })
        } else if value.contains("://") {
            Self::url(value)
        } else {
            Self::short_ssh(value)
        }
    }

    /// An address with a scheme.
    fn url(value: &str) -> Result<Self, InvalidValue> {
        let address = url::Url::parse(value).map_err(|_| InvalidValue::Malformed {
            reason: "must be an address such as `https://host/path` or `ssh://host/path`",
        })?;
        let scheme = address.scheme();
        let has_host = address.host_str().is_some_and(|host| !host.is_empty());
        if matches!(scheme, "http" | "git") {
            Err(InvalidValue::Insecure)
        } else if !REMOTE_SCHEMES.contains(&scheme) {
            Err(InvalidValue::Scheme {
                allowed: REMOTE_SCHEMES,
            })
        } else if address.password().is_some()
            || (scheme == "https" && !address.username().is_empty())
        {
            Err(InvalidValue::Credentials)
        } else if !has_host {
            Err(InvalidValue::Malformed {
                reason: "must name a host",
            })
        } else {
            Ok(Self(value.to_owned()))
        }
    }

    /// The short SSH form, `[user@]host:path`.
    fn short_ssh(value: &str) -> Result<Self, InvalidValue> {
        let well_formed = value.split_once(':').is_some_and(|(user_host, path)| {
            let host = user_host
                .rsplit_once('@')
                .map_or(user_host, |(_, host)| host);
            !host.is_empty() && !path.is_empty()
        });
        if well_formed {
            Ok(Self(value.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must be an address such as `git@host:path`",
            })
        }
    }

    /// The address, as given.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Where an instance's site repository comes from.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RepositorySource {
    /// A repository on this machine, by absolute path.
    Local(PathBuf),
    /// A remote repository.
    Remote(RemoteAddress),
}

impl RepositorySource {
    /// Reads a `repository` value. A value with `://`, or of the short SSH form `host:path` whose
    /// part before the first `:` is longer than one character and has no `/` or `\`, is a remote
    /// address; anything else is a path, resolved against `base`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Empty`], [`InvalidValue::NotAbsolute`] when a path stays relative, or the
    /// errors of [`RemoteAddress::parse`].
    pub fn parse(value: &str, base: &Path) -> Result<Self, InvalidValue> {
        if value.is_empty() {
            Err(InvalidValue::Empty)
        } else if is_remote(value) {
            RemoteAddress::parse(value).map(Self::Remote)
        } else {
            let path = base.join(value);
            if path.is_absolute() {
                Ok(Self::Local(path))
            } else {
                Err(InvalidValue::NotAbsolute)
            }
        }
    }
}

/// Whether `value` looks like a remote address rather than a path.
fn is_remote(value: &str) -> bool {
    value.contains("://")
        || value
            .split_once(':')
            .is_some_and(|(before, _)| before.chars().count() > 1 && !before.contains(['/', '\\']))
}

/// Where the protection key of the instance's secrets store comes from (the `[secrets]` settings;
/// specs/006-secrets-store research R5).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum KeySourceSettings {
    /// The platform's credential store, under an entry naming the site directory.
    #[default]
    Platform,
    /// A file of 64 hexadecimal characters, outside the site directory.
    File(PathBuf),
    /// The `WHISPER_SECRETS_KEY` environment variable.
    Environment,
}

impl KeySourceSettings {
    /// A key file at `path`, for the site in `site_directory`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::NotAbsolute`] for a relative path, and [`InvalidValue::Malformed`] for one
    /// inside the site directory, where a copy of the directory would carry the key with the
    /// store it protects.
    pub fn file(path: PathBuf, site_directory: &SiteDirectory) -> Result<Self, InvalidValue> {
        if !path.is_absolute() {
            Err(InvalidValue::NotAbsolute)
        } else if path.starts_with(site_directory.path()) {
            Err(InvalidValue::Malformed {
                reason: "must be outside the site directory, so the key is not kept beside the \
                         store it protects",
            })
        } else {
            Ok(Self::File(path))
        }
    }
}

/// What `whisper serve` serves and where (the `[server]` settings; specs/018-server-runtime
/// data-model.md).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ServerSettings {
    /// The address and port it listens on; with port 0 the system chooses a free one.
    pub listen: SocketAddr,
    /// The environment it serves; `None` for the only one a site has.
    pub environment: Option<EnvironmentName>,
    /// The machines that pass requests on to it, whose word about the visitor it takes.
    pub trusted_proxies: TrustedProxies,
    /// Where it answers in plain HTTP beside HTTPS.
    pub http_listen: HttpListen,
    /// The certificate that it encrypts with.
    pub certificate: Option<CertificateSource>,
    /// Whether a proxy encrypts for its visitors.
    pub behind_proxy: bool,
    /// The host names besides the base address's that lead to the site.
    pub additional_hosts: Vec<HostName>,
    /// Who tells it that something was pushed to its repository. Nobody can when not given.
    pub notices: Option<NoticeSender>,
}

impl Default for ServerSettings {
    /// `127.0.0.1:8080`, which only this machine can reach, the site's only environment, and the proxies
    /// of this machine.
    fn default() -> Self {
        Self {
            listen: SocketAddr::from((Ipv4Addr::LOCALHOST, 8080)),
            environment: None,
            trusted_proxies: TrustedProxies::default(),
            http_listen: HttpListen::Default,
            certificate: None,
            behind_proxy: false,
            additional_hosts: Vec::new(),
            notices: None,
        }
    }
}

impl ServerSettings {
    /// Reads an address to listen on: an IP address and a port, such as `0.0.0.0:80` or
    /// `[::1]:8080`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for anything else, such as a host name, which could stand for
    /// another address tomorrow.
    pub fn listen(value: &str) -> Result<SocketAddr, InvalidValue> {
        value.parse().map_err(|_| InvalidValue::Malformed {
            reason: "must be an IP address and a port, such as `127.0.0.1:8080`, `0.0.0.0:80`, or \
                     `[::1]:8080`",
        })
    }
}

/// One instance's machine-specific settings: its site directory, optionally where its site
/// repository comes from and the commit trust in it starts at, where its secrets' protection key
/// comes from, and what its server serves and where. Never committed to the site repository.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct InstanceSettings {
    site_directory: SiteDirectory,
    repository: Option<RepositorySource>,
    repository_certificate: Option<PathBuf>,
    trusted_commit: Option<CommitId>,
    secrets: KeySourceSettings,
    server: ServerSettings,
    outbound: OutboundSettings,
}

impl InstanceSettings {
    /// Settings for the site in `site_directory`, whose repository comes from `repository` or,
    /// when `None`, is the working copy itself. Its protection key is in the platform's store.
    #[must_use]
    pub fn new(site_directory: SiteDirectory, repository: Option<RepositorySource>) -> Self {
        Self {
            site_directory,
            repository,
            repository_certificate: None,
            trusted_commit: None,
            secrets: KeySourceSettings::Platform,
            server: ServerSettings::default(),
            outbound: OutboundSettings::default(),
        }
    }

    /// These settings with the protection key coming from `secrets`.
    #[must_use]
    pub fn with_secrets(self, secrets: KeySourceSettings) -> Self {
        Self { secrets, ..self }
    }

    /// These settings with a server that serves as `server` says.
    #[must_use]
    pub fn with_server(self, server: ServerSettings) -> Self {
        Self { server, ..self }
    }

    /// These settings with a server that reaches others as `outbound` says.
    #[must_use]
    pub fn with_outbound(self, outbound: OutboundSettings) -> Self {
        Self { outbound, ..self }
    }

    /// How its server reaches others.
    #[must_use]
    pub const fn outbound(&self) -> &OutboundSettings {
        &self.outbound
    }

    /// What its server serves, and where.
    #[must_use]
    pub const fn server(&self) -> &ServerSettings {
        &self.server
    }

    /// These settings with HTTPS remotes also trusting the certificate authority in the PEM file
    /// at `path`.
    #[must_use]
    pub fn with_repository_certificate(self, path: Option<PathBuf>) -> Self {
        Self {
            repository_certificate: path,
            ..self
        }
    }

    /// The PEM file of a certificate authority HTTPS remotes are also trusted by, besides the
    /// platform's trust store: for a self-hosted Git server with a private authority.
    #[must_use]
    pub fn repository_certificate(&self) -> Option<&Path> {
        self.repository_certificate.as_deref()
    }

    /// These settings with `commit` as the commit this instance trusts as-is.
    #[must_use]
    pub fn with_trusted_commit(self, commit: Option<CommitId>) -> Self {
        Self {
            trusted_commit: commit,
            ..self
        }
    }

    /// The commit this instance trusts as-is, with its history and the policy it holds. Every later
    /// commit must be signed by a signer that policy authorizes.
    #[must_use]
    pub const fn trusted_commit(&self) -> Option<&CommitId> {
        self.trusted_commit.as_ref()
    }

    /// Where the protection key of the secrets store comes from.
    #[must_use]
    pub const fn secrets(&self) -> &KeySourceSettings {
        &self.secrets
    }

    /// The site directory.
    #[must_use]
    pub const fn site_directory(&self) -> &SiteDirectory {
        &self.site_directory
    }

    /// Where the site repository comes from, if not the working copy itself.
    #[must_use]
    pub const fn repository(&self) -> Option<&RepositorySource> {
        self.repository.as_ref()
    }
}
