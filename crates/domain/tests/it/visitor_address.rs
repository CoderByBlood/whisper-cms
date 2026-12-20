//! Who sent a request (specs/019-ingress-controller data-model.md `VisitorAddress`,
//! `TrustedProxies`; research R6).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::IpAddr;

use domain::configuration::InvalidValue;
use domain::ingress::{Network, TrustedProxies, Visitor, VisitorAddress};
use proptest::prelude::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn visitor(text: &str) -> VisitorAddress {
    VisitorAddress::of(ip(text))
}

fn known(text: &str) -> Visitor {
    Visitor::Known(visitor(text))
}

fn trusting(networks: &[&str]) -> TrustedProxies {
    let networks = networks.iter().map(|text| Network::parse(text).unwrap());
    TrustedProxies::new(networks.collect()).unwrap()
}

#[test]
fn an_ipv4_address_is_one_visitor() {
    assert_eq!(visitor("192.0.2.1"), visitor("192.0.2.1"));
    assert_ne!(visitor("192.0.2.1"), visitor("192.0.2.2"));
}

#[test]
fn an_ipv6_network_of_64_bits_is_one_visitor() {
    assert_eq!(visitor("2001:db8:1:2::1"), visitor("2001:db8:1:2:ffff::9"));
    assert_ne!(visitor("2001:db8:1:2::1"), visitor("2001:db8:1:3::1"));
}

#[test]
fn an_ipv4_address_written_as_ipv6_is_the_same_visitor() {
    assert_eq!(visitor("::ffff:192.0.2.1"), visitor("192.0.2.1"));
    assert_ne!(visitor("::ffff:192.0.2.1"), visitor("::ffff:192.0.2.2"));
    assert_ne!(visitor("::"), visitor("0.0.0.0"));
}

#[test]
fn a_visitor_address_does_not_show_itself() {
    let shown = format!("{:?}", known("192.0.2.1"));
    assert_eq!(shown, "Known(VisitorAddress([redacted]))");
}

#[test]
fn networks_are_addresses_or_addresses_with_fixed_bits() {
    for text in [
        "192.0.2.1",
        "10.0.0.0/8",
        "0.0.0.0/0",
        "192.0.2.1/32",
        "::1",
        "2001:db8::/32",
        "::/0",
        "2001:db8::1/128",
        "::ffff:10.0.0.0/104",
    ] {
        assert!(Network::parse(text).is_ok(), "{text}");
    }
    for text in [
        "",
        "proxy.example.com",
        "192.0.2.1:80",
        "192.0.2.1/",
        "192.0.2.1/33",
        "192.0.2.1/+8",
        "192.0.2.1/x",
        "::1/129",
        "::1/999",
        "10.0.0.0/8/8",
        " 10.0.0.1",
    ] {
        let refused = Network::parse(text);
        assert!(
            matches!(refused, Err(InvalidValue::Malformed { .. })),
            "{text}"
        );
    }
}

#[test]
fn a_network_has_no_bits_after_its_fixed_ones() {
    for text in ["10.0.0.1/8", "2001:db8::1/32", "1.0.0.0/0"] {
        let error = Network::parse(text).unwrap_err().to_string();
        assert!(error.contains("after the fixed ones"), "{text}: {error}");
    }
}

#[test]
fn only_machines_in_a_network_are_trusted() {
    let proxies = trusting(&["10.0.0.0/8", "192.0.2.1", "2001:db8::/32"]);
    for text in [
        "10.0.0.0",
        "10.255.255.255",
        "::ffff:10.1.2.3",
        "192.0.2.1",
        "2001:db8:ffff::1",
    ] {
        assert!(proxies.trusts(ip(text)), "{text}");
    }
    for text in [
        "11.0.0.0",
        "9.255.255.255",
        "192.0.2.2",
        "2001:db9::",
        "::a00:1",
    ] {
        assert!(!proxies.trusts(ip(text)), "{text}");
    }
    assert!(trusting(&["0.0.0.0/0"]).trusts(ip("203.0.113.9")));
    assert!(!trusting(&["0.0.0.0/0"]).trusts(ip("2001:db8::1")));
    assert!(trusting(&["::/0"]).trusts(ip("2001:db8::1")));
    assert!(trusting(&["::ffff:10.0.0.0/104"]).trusts(ip("10.9.9.9")));
}

#[test]
fn this_machine_alone_is_trusted_unless_told_otherwise() {
    let proxies = TrustedProxies::default();
    assert_eq!(proxies, trusting(&["127.0.0.0/8", "::1"]));
    let shown: Vec<_> = proxies.networks().iter().map(ToString::to_string).collect();
    assert_eq!(shown, ["127.0.0.0/8", "::1"]);
    assert!(proxies.trusts(ip("127.0.0.1")));
    assert!(!proxies.trusts(ip("192.168.0.1")));
    assert!(!trusting(&[]).trusts(ip("127.0.0.1")));
}

#[test]
fn at_most_a_hundred_networks_are_trusted() {
    let network = Network::parse("192.0.2.1").unwrap();
    assert!(TrustedProxies::new(vec![network; 100]).is_ok());
    assert_eq!(
        TrustedProxies::new(vec![network; 101]),
        Err(InvalidValue::TooMany { max: 100 })
    );
}

#[test]
fn an_untrusted_machine_speaks_for_itself_alone() {
    let proxies = trusting(&["10.0.0.0/8"]);
    for stated in [&[][..], &["198.51.100.7"], &["nonsense"]] {
        assert_eq!(proxies.visitor(ip("192.0.2.1"), stated), known("192.0.2.1"));
    }
}

#[test]
fn a_trusted_machine_names_the_visitor_from_the_right() {
    let proxies = trusting(&["10.0.0.0/8"]);
    for (stated, expected) in [
        (&["198.51.100.7"][..], "198.51.100.7"),
        // What the visitor wrote themselves is further left.
        (&["203.0.113.1, 198.51.100.7"], "198.51.100.7"),
        (&["203.0.113.1", "198.51.100.7, 10.0.0.2"], "198.51.100.7"),
        (&["nonsense, 198.51.100.7,10.0.0.2"], "198.51.100.7"),
        // Every machine is trusted: the one that asked first.
        (&["10.0.0.3, 10.0.0.2"], "10.0.0.3"),
        (&["198.51.100.7:4711"], "198.51.100.7"),
        (&["2001:db8::7"], "2001:db8::7"),
        (&["[2001:db8::7]"], "2001:db8::7"),
        (&["[2001:db8::7]:4711"], "2001:db8::7"),
    ] {
        assert_eq!(
            proxies.visitor(ip("10.0.0.1"), stated),
            known(expected),
            "{stated:?}"
        );
    }
}

#[test]
fn a_statement_that_cannot_be_read_leaves_the_visitor_unknown() {
    let proxies = trusting(&["10.0.0.0/8"]);
    for stated in [
        &[][..],
        &[""],
        &["unknown"],
        &["198.51.100.7, "],
        &["198.51.100.7, unknown, 10.0.0.2"],
        &["[198.51.100.7"],
        &["198.51.100.7]"],
        &["198.51.100.7:port"],
    ] {
        assert_eq!(
            proxies.visitor(ip("10.0.0.1"), stated),
            Visitor::Unknown,
            "{stated:?}"
        );
    }
}

proptest! {
    /// Nothing a visitor writes left of what a proxy added changes who they are.
    #[test]
    fn what_is_left_of_the_visitor_changes_nothing(
        made_up in "[ -~]{0,40}",
        address in any::<u32>(),
        separate in any::<bool>(),
    ) {
        let proxies = trusting(&["10.0.0.0/8"]);
        let address = IpAddr::from(address.to_be_bytes());
        prop_assume!(!proxies.trusts(address));
        let added = address.to_string();
        let joined = format!("{made_up}, {added}");
        let stated = if separate { vec![made_up.as_str(), &added] } else { vec![joined.as_str()] };
        prop_assert_eq!(
            proxies.visitor(ip("10.0.0.1"), &stated),
            Visitor::Known(VisitorAddress::of(address))
        );
    }
}
