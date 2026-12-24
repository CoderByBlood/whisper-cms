//! Which addresses are of the internet, and which are of the operator's own networks (research R6).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// The ranges of IPv4 that are not public, by their first address and the bits that they share, from
/// IANA's registry of special addresses.
const SPECIAL_V4: [(Ipv4Addr, u32); 15] = [
    // This network.
    (Ipv4Addr::UNSPECIFIED, 8),
    // Private.
    (Ipv4Addr::new(10, 0, 0, 0), 8),
    (Ipv4Addr::new(172, 16, 0, 0), 12),
    (Ipv4Addr::new(192, 168, 0, 0), 16),
    // Shared by the customers of a provider.
    (Ipv4Addr::new(100, 64, 0, 0), 10),
    // This machine.
    (Ipv4Addr::new(127, 0, 0, 0), 8),
    // This link, where clouds answer with keys.
    (Ipv4Addr::new(169, 254, 0, 0), 16),
    // Assigned to protocols.
    (Ipv4Addr::new(192, 0, 0, 0), 24),
    // For documentation.
    (Ipv4Addr::new(192, 0, 2, 0), 24),
    (Ipv4Addr::new(198, 51, 100, 0), 24),
    (Ipv4Addr::new(203, 0, 113, 0), 24),
    // Relays of 6to4.
    (Ipv4Addr::new(192, 88, 99, 0), 24),
    // For measuring.
    (Ipv4Addr::new(198, 18, 0, 0), 15),
    // To many, reserved, and to all.
    (Ipv4Addr::new(224, 0, 0, 0), 4),
    (Ipv4Addr::new(240, 0, 0, 0), 4),
];

/// The only range of IPv6 that is given out.
const GIVEN_V6: (Ipv6Addr, u32) = (Ipv6Addr::new(0x2000, 0, 0, 0, 0, 0, 0, 0), 3);

/// What of it is not public.
const SPECIAL_V6: [(Ipv6Addr, u32); 4] = [
    // Assigned to protocols, Teredo among them.
    (Ipv6Addr::new(0x2001, 0, 0, 0, 0, 0, 0, 0), 23),
    // For documentation.
    (Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 0), 32),
    (Ipv6Addr::new(0x3fff, 0, 0, 0, 0, 0, 0, 0), 20),
    // 6to4, which has any IPv4 address in it.
    (Ipv6Addr::new(0x2002, 0, 0, 0, 0, 0, 0, 0), 16),
];

/// The first 96 bits of addresses that lead to IPv4 through NAT64.
const NAT64: (Ipv6Addr, u32) = (Ipv6Addr::new(0x64, 0xff9b, 0, 0, 0, 0, 0, 0), 96);

/// Whether `address` is one of the internet. An IPv4 address inside an IPv6 one, mapped or for NAT64,
/// is judged as that IPv4 address.
///
/// ```
/// use domain::service::is_public;
///
/// assert!(is_public([9, 9, 9, 9].into()));
/// assert!(!is_public([169, 254, 169, 254].into()));
/// assert!(!is_public("::ffff:10.0.0.7".parse()?));
/// # Ok::<(), std::net::AddrParseError>(())
/// ```
#[must_use]
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => {
            let bits = address.to_bits();
            !SPECIAL_V4
                .iter()
                .any(|(first, shared)| (first.to_bits() ^ bits) >> (32 - shared) == 0)
        }
        IpAddr::V6(address) => {
            let among = |(first, shared): &(Ipv6Addr, u32)| {
                (first.to_bits() ^ address.to_bits()) >> (128 - shared) == 0
            };
            let [.., a, b, c, d] = address.octets();
            let through = among(&NAT64).then_some(Ipv4Addr::new(a, b, c, d));
            address.to_ipv4_mapped().or(through).map_or_else(
                || among(&GIVEN_V6) && !SPECIAL_V6.iter().any(among),
                |inside| is_public(inside.into()),
            )
        }
    }
}
