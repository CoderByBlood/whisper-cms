//! The host of a service, as manifests, grants, and calls write it.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use crate::configuration::InvalidValue;
use crate::serving_way::is_name;

/// The port of a service that names none.
const HTTPS_PORT: u16 = 443;

/// What a host is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HostName<'a> {
    /// A name in DNS, in lower case.
    Name(&'a str),
    /// An address.
    Address(IpAddr),
}

/// The host of a service with its port, such as `api.mail.example` or `pay.example:8443`. There is one
/// way to write each, so that a grant and a declaration of the same host are equal; hosts are in the
/// order of these texts.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ServiceHost {
    text: String,
    address: Option<IpAddr>,
    port: u16,
}

impl ServiceHost {
    /// Reads a host. The port 443 need not be given, and is left out.
    ///
    /// ```
    /// use domain::service::ServiceHost;
    ///
    /// let host = ServiceHost::parse("pay.example:8443")?;
    /// assert_eq!((host.as_str(), host.port()), ("pay.example:8443", 8443));
    /// assert!(ServiceHost::parse("https://pay.example").is_err());
    /// assert!(ServiceHost::parse("*.pay.example").is_err());
    /// # Ok::<(), domain::configuration::InvalidValue>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for all but a name in lower case, an IPv4 address, or an IPv6
    /// address in brackets and in its shortest form; and for a port that is not from 1 to 65535.
    /// Names that some programs read as addresses, such as `127.1`, are none.
    pub fn parse(text: &str) -> Result<Self, InvalidValue> {
        read(text).ok_or(InvalidValue::Malformed {
            reason: "must be a host in lower case, with a port if it is not 443, such as \
                     `api.mail.example` or `pay.example:8443`, without `https://`, a path, or `*`",
        })
    }

    /// The host as it is written.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Its name or address.
    #[must_use]
    pub fn name(&self) -> HostName<'_> {
        self.address.map_or_else(
            || {
                let name = self.text.split_once(':').map(|(name, _)| name);
                HostName::Name(name.unwrap_or(&self.text))
            },
            HostName::Address,
        )
    }

    /// Its port.
    #[must_use]
    pub const fn port(&self) -> u16 {
        self.port
    }

    /// Whether it can only be in a network of the operator's: it is an address, or a name without a
    /// dot, which nobody else can give a meaning to.
    #[must_use]
    pub fn needs_internal(&self) -> bool {
        match self.name() {
            HostName::Name(name) => !name.contains('.'),
            HostName::Address(_) => true,
        }
    }
}

impl fmt::Display for ServiceHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Reads a host with its port.
fn read(text: &str) -> Option<ServiceHost> {
    let (written, address, port) = if let Some(rest) = text.strip_prefix('[') {
        let (address, port) = rest.split_once(']')?;
        let read: Ipv6Addr = address.parse().ok()?;
        let port = match port {
            "" => None,
            port => Some(port.strip_prefix(':')?),
        };
        // One address has one text.
        (read.to_string() == address).then_some((
            format!("[{address}]"),
            Some(read.into()),
            port,
        ))?
    } else {
        let (name, port) = match text.split_once(':') {
            Some((name, port)) => (name, Some(port)),
            None => (text, None),
        };
        let address = name.parse::<Ipv4Addr>().ok().map(IpAddr::from);
        (address.is_some() || is_plain_name(name)).then_some((name.to_owned(), address, port))?
    };
    let port = port.map_or(Some(HTTPS_PORT), read_port)?;
    let text = if port == HTTPS_PORT {
        written
    } else {
        format!("{written}:{port}")
    };
    Some(ServiceHost {
        text,
        address,
        port,
    })
}

/// Whether `text` is a name, and nothing that some programs read as an address.
fn is_plain_name(text: &str) -> bool {
    let last = text.rsplit('.').next().unwrap_or_default();
    let digits = last.bytes().all(|byte| byte.is_ascii_digit());
    let hexadecimal = last
        .strip_prefix("0x")
        .is_some_and(|rest| rest.bytes().all(|byte| byte.is_ascii_hexdigit()));
    let lower = !text.bytes().any(|byte| byte.is_ascii_uppercase());
    is_name(text) && lower && !digits && !hexadecimal
}

/// Reads a port, which is written without zeros before it.
fn read_port(text: &str) -> Option<u16> {
    let plain = text.bytes().all(|byte| byte.is_ascii_digit()) && !text.starts_with('0');
    text.parse().ok().filter(|_| plain)
}
