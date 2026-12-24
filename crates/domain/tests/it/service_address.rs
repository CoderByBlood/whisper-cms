//! Contract tests of which addresses are public (specs/028-outbound-network research R6).

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use domain::service::is_public;
use proptest::prelude::*;

/// The first and the last address of each range that is not public, and whether its neighbours are.
const RANGES_V4: [(&str, &str); 15] = [
    ("0.0.0.0", "0.255.255.255"),
    ("10.0.0.0", "10.255.255.255"),
    ("100.64.0.0", "100.127.255.255"),
    ("127.0.0.0", "127.255.255.255"),
    ("169.254.0.0", "169.254.255.255"),
    ("172.16.0.0", "172.31.255.255"),
    ("192.0.0.0", "192.0.0.255"),
    ("192.0.2.0", "192.0.2.255"),
    ("192.88.99.0", "192.88.99.255"),
    ("192.168.0.0", "192.168.255.255"),
    ("198.18.0.0", "198.19.255.255"),
    ("198.51.100.0", "198.51.100.255"),
    ("203.0.113.0", "203.0.113.255"),
    ("224.0.0.0", "239.255.255.255"),
    ("240.0.0.0", "255.255.255.255"),
];

const RANGES_V6: [(&str, &str); 5] = [
    ("::", "1fff:ffff:ffff:ffff:ffff:ffff:ffff:ffff"),
    ("2001::", "2001:1ff:ffff:ffff:ffff:ffff:ffff:ffff"),
    ("2001:db8::", "2001:db8:ffff:ffff:ffff:ffff:ffff:ffff"),
    ("2002::", "2002:ffff:ffff:ffff:ffff:ffff:ffff:ffff"),
    ("3fff::", "3fff:fff:ffff:ffff:ffff:ffff:ffff:ffff"),
];

#[test]
fn no_special_range_of_ipv4_is_public() {
    for (first, last) in RANGES_V4 {
        let (first, last): (Ipv4Addr, Ipv4Addr) = (first.parse().unwrap(), last.parse().unwrap());
        for inside in [first, last] {
            assert!(!is_public(inside.into()), "{inside}");
        }
        let around = [
            first.to_bits().checked_sub(1),
            last.to_bits().checked_add(1),
        ];
        for outside in around.into_iter().flatten().map(Ipv4Addr::from_bits) {
            // The only two ranges that touch.
            let next = outside == Ipv4Addr::new(239, 255, 255, 255)
                || outside == Ipv4Addr::new(240, 0, 0, 0);
            assert_eq!(is_public(outside.into()), !next, "{outside}");
        }
    }
}

#[test]
fn no_special_range_of_ipv6_is_public() {
    for (first, last) in RANGES_V6 {
        let (first, last): (Ipv6Addr, Ipv6Addr) = (first.parse().unwrap(), last.parse().unwrap());
        for inside in [first, last] {
            assert!(!is_public(inside.into()), "{inside}");
        }
        let around = [
            first.to_bits().checked_sub(1),
            last.to_bits().checked_add(1),
        ];
        for outside in around.into_iter().flatten().map(Ipv6Addr::from_bits) {
            assert!(is_public(outside.into()), "{outside}");
        }
    }
    for text in [
        "4000::", "fc00::1", "fe80::1", "fec0::1", "ff02::1", "5f00::1", "::1",
    ] {
        let address: Ipv6Addr = text.parse().unwrap();
        assert!(!is_public(address.into()), "{text}");
    }
    for text in ["2606:4700::1111", "2a00:1450::1", "3ffe::1"] {
        let address: Ipv6Addr = text.parse().unwrap();
        assert!(is_public(address.into()), "{text}");
    }
}

proptest! {
    #[test]
    fn an_address_of_ipv4_is_judged_alike_in_ipv6(bits: u32) {
        let address = Ipv4Addr::from_bits(bits);
        let public = is_public(address.into());
        let nat64 = Ipv6Addr::from_bits((0x0064_ff9b_u128 << 96) | u128::from(bits));
        prop_assert_eq!(is_public(IpAddr::V6(address.to_ipv6_mapped())), public);
        prop_assert_eq!(is_public(IpAddr::V6(nat64)), public);
        // Local NAT64 leads into a network of one's own.
        let local = Ipv6Addr::from_bits((0x0064_ff9b_0001_u128 << 80) | u128::from(bits));
        prop_assert!(!is_public(IpAddr::V6(local)));
    }
}
