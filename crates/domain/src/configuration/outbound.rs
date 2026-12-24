//! How a server reaches others: through a proxy or not (the `[outbound]` settings;
//! specs/028-outbound-network contracts/configuration.md, *Instance settings*).

use std::fmt;
use std::net::Ipv6Addr;

use zeroize::Zeroizing;

use super::InvalidValue;
use crate::ingress::Network;
use crate::secrets::SecretValue;
use crate::serving_way::HostName;

/// The most hosts and networks that are reached directly.
const MAX_DIRECT: usize = 100;

/// The most characters of the name of a user of a proxy.
const MAX_USER: usize = 128;

/// The address of a proxy: whether it is reached encrypted, its host, and its port.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProxyAddress {
    encrypted: bool,
    host: String,
}

impl ProxyAddress {
    /// Reads an address such as `http://proxy.example.lan:3128`.
    ///
    /// ```
    /// use domain::configuration::ProxyAddress;
    ///
    /// let address = ProxyAddress::parse("http://proxy.example.lan:3128")?;
    /// assert_eq!(address.host(), "proxy.example.lan:3128");
    /// assert!(ProxyAddress::parse("http://proxy.example.lan").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Credentials`] for one with a user or password, and [`InvalidValue::Malformed`] for
    /// all else but `http://` or `https://` with a host and a port.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        if text.contains('@') {
            return Err(InvalidValue::Credentials);
        }
        let lower = text.to_ascii_lowercase();
        let plain = lower.strip_prefix("http://").map(|host| (false, host));
        plain
            .or_else(|| lower.strip_prefix("https://").map(|host| (true, host)))
            .filter(|(_, host)| is_host_and_port(host))
            .map(|(encrypted, host)| Self {
                encrypted,
                host: host.to_owned(),
            })
            .ok_or(InvalidValue::Malformed {
                reason: "must be `http://` or `https://` with a host and a port, such as \
                         `http://proxy.example.lan:3128`, without a path, or `none`",
            })
    }

    /// `http` or `https`: how the proxy itself is reached.
    #[must_use]
    pub const fn scheme(&self) -> &'static str {
        if self.encrypted { "https" } else { "http" }
    }

    /// The whole address, as something to keep secret.
    #[must_use]
    pub fn whole(&self) -> SecretValue {
        SecretValue::of(self.to_string().into_bytes())
    }

    /// The whole address, with `user` and `password` before the host, where every byte that is no letter or
    /// digit is written as `%` and its number. `None` for a password that is not UTF-8, or too long.
    #[must_use]
    pub fn with_user(&self, user: &ProxyUser, password: &SecretValue) -> Option<SecretValue> {
        let password = str::from_utf8(password.expose()).ok()?;
        let (user, password) = (encoded(user.as_str()), encoded(password));
        SecretValue::new(
            format!("{}://{}:{}@{}", self.scheme(), *user, *password, self.host).into_bytes(),
        )
        .ok()
    }

    /// The proxy that the value of a variable such as `HTTPS_PROXY` names, and its whole address, which can
    /// have a user and a password. Without a scheme, `http://` is meant, and without a port, that of the
    /// scheme. `None` for what no proxy can be reached with, such as `socks5://`.
    #[must_use]
    pub fn of_variable(value: &str) -> Option<(Self, SecretValue)> {
        let (scheme, rest) = value.split_once("://").unwrap_or(("http", value));
        let rest = rest.split(['/', '?', '#']).next().unwrap_or_default();
        let (user, host) = rest.rsplit_once('@').unwrap_or(("", rest));
        let parse = |host: &str| Self::parse(&format!("{scheme}://{host}"));
        let port = if scheme.eq_ignore_ascii_case("https") {
            443
        } else {
            80
        };
        let address = parse(host).or_else(|_| parse(&format!("{host}:{port}")));
        let address = address.ok()?;
        // Anything else is no part of an address, and has to be written with `%`.
        let plain = |byte: u8| byte.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:%".contains(&byte);
        if !user.bytes().all(plain) {
            return None;
        }
        let whole = if user.is_empty() {
            address.whole()
        } else {
            let whole = format!("{}://{user}@{}", address.scheme(), address.host);
            SecretValue::of(whole.into_bytes())
        };
        Some((address, whole))
    }

    /// The host and the port, as `proxy.example.lan:3128`.
    #[must_use]
    pub fn host(&self) -> &str {
        &self.host
    }
}

impl fmt::Display for ProxyAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}://{}", self.scheme(), self.host)
    }
}

/// `text` with every byte that is no letter or digit as `%` and its number.
fn encoded(text: &str) -> Zeroizing<String> {
    let digit = |value: u8| char::from_digit(value.into(), 16).map(|c| c.to_ascii_uppercase());
    let mut encoded = Zeroizing::new(String::with_capacity(text.len().saturating_mul(3)));
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() {
            encoded.push(char::from(byte));
        } else {
            encoded.push('%');
            encoded.extend([digit(byte >> 4), digit(byte & 15)].into_iter().flatten());
        }
    }
    encoded
}

/// Whether `text` is a name or an address, and a port. Names in private networks may have a `_`.
fn is_host_and_port(text: &str) -> bool {
    text.rsplit_once(':').is_some_and(|(host, port)| {
        let digits = port.bytes().all(|byte| byte.is_ascii_digit());
        let port = digits && port.parse::<u16>().is_ok_and(|port| port > 0);
        let address = host
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'));
        let named = |byte: u8| byte.is_ascii_alphanumeric() || b".-_".contains(&byte);
        port && address.map_or(!host.is_empty() && host.bytes().all(named), |address| {
            address.parse::<Ipv6Addr>().is_ok()
        })
    })
}

/// Who a proxy knows the server as.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct ProxyUser(String);

impl ProxyUser {
    /// Checks a name.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] unless it has 1 to 128 visible characters of ASCII without `:`, which
    /// would end it.
    pub fn new(text: &str) -> Result<Self, InvalidValue> {
        let visible = text
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && byte != b':');
        if visible && (1..=MAX_USER).contains(&text.len()) {
            Ok(Self(text.to_owned()))
        } else {
            Err(InvalidValue::Malformed {
                reason: "must have 1 to 128 visible characters without `:` and spaces",
            })
        }
    }

    /// The name.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ProxyUser {
    /// Not the name, which can be half of what the proxy asks for.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProxyUser")
    }
}

/// The hosts, with those below them, and the networks that are reached without the proxy.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct DirectHosts(Vec<String>);

impl DirectHosts {
    /// Reads one of them: a host name such as `example.lan`, or a network such as `10.0.0.0/8`.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for anything else.
    pub fn read(text: &str) -> Result<String, InvalidValue> {
        let network = Network::parse(text).map(|network| network.to_string());
        let host = || HostName::parse(text).map(|host| host.as_str().to_owned());
        network.or_else(|_| host()).map_err(|_| InvalidValue::Malformed {
            reason: "must be a host name, such as `example.lan`, which holds for those below it too, or \
                     an IP address or a network, such as `10.0.0.0/8`, without a scheme, a port, or `*`",
        })
    }

    /// Those that [`DirectHosts::read`] gave.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than 100.
    pub fn new(hosts: Vec<String>) -> Result<Self, InvalidValue> {
        if hosts.len() > MAX_DIRECT {
            Err(InvalidValue::TooMany { max: MAX_DIRECT })
        } else {
            Ok(Self(hosts))
        }
    }

    /// Each of them.
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(String::as_str)
    }
}

/// How a server reaches the services that its plugins call, and its certificate authority.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub enum OutboundSettings {
    /// As the usual variables say, such as `HTTPS_PROXY`.
    #[default]
    Variables,
    /// Without a proxy, whatever the variables say.
    Direct,
    /// Through a proxy.
    Proxy {
        /// Where it is.
        address: ProxyAddress,
        /// Who it knows the server as, if it asks. The password is in the secrets store.
        user: Option<ProxyUser>,
        /// What is reached without it.
        direct: DirectHosts,
    },
}

impl fmt::Debug for OutboundSettings {
    /// Only which of them it is.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Variables => "Variables",
            Self::Direct => "Direct",
            Self::Proxy { .. } => "Proxy",
        })
    }
}
