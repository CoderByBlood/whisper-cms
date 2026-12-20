//! Who a request comes from (specs/019-ingress-controller research R6).

use std::fmt;
use std::net::{IpAddr, Ipv6Addr, SocketAddr};

use crate::REDACTED;
use crate::configuration::InvalidValue;

/// The most networks that may be trusted.
pub const MAX_NETWORKS: usize = 100;

/// Whom limits apply to: an IPv4 address, or a network of 64 bits of IPv6, which is what one
/// household or machine is given. It is personal, so no text form shows it.
///
/// 8 bytes, as a server remembers very many: the first half of an IPv6 address, where those of
/// IPv4 stand in `0:ffff::/32`, which is reserved and no visitor's.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct VisitorAddress(u64);

/// Where IPv4 addresses stand among the networks of IPv6.
const IPV4: u64 = 0xffff_0000_0000;

impl VisitorAddress {
    /// The visitor at `address`. An IPv6 address that stands for an IPv4 one is that one.
    #[must_use]
    pub fn of(address: IpAddr) -> Self {
        Self(match address.to_canonical() {
            IpAddr::V4(address) => IPV4 | u64::from(address.to_bits()),
            // Always 64 bits.
            IpAddr::V6(address) => u64::try_from(address.to_bits() >> 64).unwrap_or_default(),
        })
    }
}

impl fmt::Debug for VisitorAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "VisitorAddress({REDACTED})")
    }
}

/// Who a request comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Visitor {
    /// The visitor at this address.
    Known(VisitorAddress),
    /// A trusted proxy passed the request on without saying for whom, or not readably.
    Unknown,
}

/// The addresses that begin with the same bits; one address alone when all of them are fixed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Network {
    /// An IPv4 address, or an IPv6 address that stands for none.
    address: IpAddr,
    /// How many of its first bits are fixed.
    fixed: u32,
}

/// The bits of `address`, and how many there are.
fn bits(address: IpAddr) -> (u128, u32) {
    match address {
        IpAddr::V4(address) => (address.to_bits().into(), 32),
        IpAddr::V6(address) => (address.to_bits(), 128),
    }
}

impl fmt::Display for Network {
    /// As [`Network::parse`] reads it, an address alone without the number of its bits.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { address, fixed } = self;
        let (_, length) = bits(*address);
        if *fixed == length {
            write!(f, "{address}")
        } else {
            write!(f, "{address}/{fixed}")
        }
    }
}

impl Network {
    /// Reads an IP address, or one with `/` and the number of its fixed bits.
    ///
    /// ```
    /// # use domain::ingress::Network;
    /// assert!(Network::parse("10.0.0.0/8").is_ok());
    /// assert!(Network::parse("10.0.0.1/8").is_err());
    /// ```
    ///
    /// # Errors
    ///
    /// [`InvalidValue::Malformed`] for anything else, for more fixed bits than the address has, and
    /// when a bit after them is not 0.
    pub fn parse(value: &str) -> Result<Self, InvalidValue> {
        let (address, fixed) = value
            .split_once('/')
            .map_or((value, None), |(address, fixed)| (address, Some(fixed)));
        let read = address.parse::<IpAddr>().ok().and_then(|address| {
            let (_, length) = bits(address);
            fixed
                .map_or(Some(length), |fixed| {
                    fixed
                        .bytes()
                        .all(|byte| byte.is_ascii_digit())
                        .then(|| fixed.parse().ok())
                        .flatten()
                        .filter(|fixed| *fixed <= length)
                })
                .map(|fixed| (address, fixed))
        });
        match read {
            None => Err(InvalidValue::Malformed {
                reason: "must be an IP address, such as `192.0.2.10`, or a network, such as \
                         `10.0.0.0/8` or `2001:db8::/32`",
            }),
            Some((address, fixed)) if !Self { address, fixed }.has_nothing_after() => {
                Err(InvalidValue::Malformed {
                    reason: "must have no bits set after the fixed ones, as `10.0.0.0/8` has none",
                })
            }
            Some((address, fixed)) => Ok(Self::canonical(address, fixed)),
        }
    }

    /// The network, as one of IPv4 when it is written as one of IPv6 that stand for it.
    fn canonical(address: IpAddr, fixed: u32) -> Self {
        match (address, address.to_canonical()) {
            (IpAddr::V6(_), canonical @ IpAddr::V4(_)) if fixed >= 96 => Self {
                address: canonical,
                fixed: fixed.saturating_sub(96),
            },
            _ => Self { address, fixed },
        }
    }

    /// Whether its bits after the fixed ones are 0.
    fn has_nothing_after(&self) -> bool {
        let (bits, length) = bits(self.address);
        bits & after(length, self.fixed) == 0
    }

    /// Whether `address`, which is canonical, is in it.
    fn has(&self, address: IpAddr) -> bool {
        let ((own, length), (other, others)) = (bits(self.address), bits(address));
        length == others && own == other & !after(length, self.fixed)
    }
}

/// The bits after the first `fixed` of `length`.
fn after(length: u32, fixed: u32) -> u128 {
    !u128::MAX
        .checked_shl(length.saturating_sub(fixed))
        .unwrap_or_default()
}

/// The machines whose word about who sent a request is taken: those that pass requests on to this
/// server.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TrustedProxies(Vec<Network>);

impl Default for TrustedProxies {
    /// The addresses of this machine itself: `127.0.0.0/8` and `::1`.
    fn default() -> Self {
        Self(vec![
            Network {
                address: IpAddr::from([127, 0, 0, 0]),
                fixed: 8,
            },
            Network {
                address: IpAddr::V6(Ipv6Addr::LOCALHOST),
                fixed: 128,
            },
        ])
    }
}

impl TrustedProxies {
    /// Trusts the machines in `networks`, and nobody when there are none.
    ///
    /// # Errors
    ///
    /// [`InvalidValue::TooMany`] for more than [`MAX_NETWORKS`].
    pub fn new(networks: Vec<Network>) -> Result<Self, InvalidValue> {
        if networks.len() > MAX_NETWORKS {
            Err(InvalidValue::TooMany { max: MAX_NETWORKS })
        } else {
            Ok(Self(networks))
        }
    }

    /// The networks trusted.
    #[must_use]
    pub fn networks(&self) -> &[Network] {
        &self.0
    }

    /// Whether the machine at `address` is trusted.
    #[must_use]
    pub fn trusts(&self, address: IpAddr) -> bool {
        let address = address.to_canonical();
        self.0.iter().any(|network| network.has(address))
    }

    /// Who sent a request that came from the machine `peer` with the `X-Forwarded-For` lines
    /// `forwarded`, in their order.
    ///
    /// Each proxy adds at the right whom it got the request from, so the visitor is the first from
    /// the right who is not trusted, and what they wrote further left counts for nothing. When
    /// everyone is trusted, the visitor is the leftmost.
    ///
    /// ```
    /// # use domain::ingress::{TrustedProxies, Visitor, VisitorAddress};
    /// let ip = |text: &str| text.parse().unwrap();
    /// let proxies = TrustedProxies::default();
    /// let visitor = proxies.visitor(ip("127.0.0.1"), &["203.0.113.1, 198.51.100.7"]);
    /// assert_eq!(visitor, Visitor::Known(VisitorAddress::of(ip("198.51.100.7"))));
    /// ```
    #[must_use]
    pub fn visitor(&self, peer: IpAddr, forwarded: &[&str]) -> Visitor {
        if !self.trusts(peer) {
            return Visitor::Known(VisitorAddress::of(peer));
        }
        let stated = || {
            forwarded
                .iter()
                .rev()
                .flat_map(|line| line.rsplit(','))
                .map(stated)
        };
        stated()
            .find(|address| !address.is_some_and(|address| self.trusts(address)))
            .or_else(|| stated().next_back())
            .flatten()
            .map_or(Visitor::Unknown, |address| {
                Visitor::Known(VisitorAddress::of(address))
            })
    }
}

/// The address in one entry of `X-Forwarded-For`, which may have a port, and brackets around an
/// IPv6 address.
fn stated(entry: &str) -> Option<IpAddr> {
    let entry = entry.trim();
    entry
        .parse()
        .ok()
        .or_else(|| {
            entry
                .parse()
                .ok()
                .map(|with_port: SocketAddr| with_port.ip())
        })
        .or_else(|| {
            entry
                .strip_prefix('[')
                .and_then(|entry| entry.strip_suffix(']'))
                .and_then(|entry| entry.parse().ok().map(IpAddr::V6))
        })
}
