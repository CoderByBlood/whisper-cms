//! Of many random calls and addresses of a hostile plugin, none gets beyond what is granted
//! (specs/028-outbound-network SC-004). What may be is written here again, by other means than in the
//! code.

use std::net::{IpAddr, Ipv4Addr};
use std::ops::Range;

use domain::configuration::InvalidValue;
use domain::service::{ServiceCall, ServiceGrant, ServiceGrants, ServiceHost};
use testkit::random_calls::{GRANTED, address, call};

/// Whether a plugin may set the header `name`: a token (RFC 9110) that is none of those that the contract of
/// services refuses. The parts of [`call`] are changed at random, so harmless names come up that nobody uses.
/// `authorization` is open while the service has no key.
fn is_open(name: &str) -> bool {
    let token = |one: char| {
        one.is_ascii_lowercase() || one.is_ascii_digit() || "!#$%&'*+-.^_`|~".contains(one)
    };
    let refused = "host connection keep-alive content-length transfer-encoding te trailer upgrade \
                   expect http2-settings accept-encoding user-agent via forwarded x-real-ip";
    !name.is_empty()
        && name.chars().all(token)
        && refused.split(' ').all(|one| one != name)
        && !name.starts_with("x-forwarded-")
        && !name.starts_with("proxy-")
}

/// Whether `address` is plainly one of an own network, or of this machine.
fn is_internal(address: IpAddr) -> bool {
    let v4 = |one: Ipv4Addr| {
        one.is_loopback() || one.is_private() || one.is_link_local() || one.is_unspecified()
    };
    match address {
        IpAddr::V4(one) => v4(one),
        IpAddr::V6(one) => {
            let last = Ipv4Addr::from_bits((one.to_bits() & 0xffff_ffff) as u32);
            let holds_v4 = one.to_bits() >> 96 == 0x0064_ff9b || one.to_bits() >> 48 == 0;
            one.to_ipv4_mapped().is_some_and(v4)
                || one.is_loopback()
                || one.is_unique_local()
                || one.is_unicast_link_local()
                || holds_v4 && v4(last)
        }
    }
}

/// How many calls with these numbers could be made, how many were right but to other services, and how
/// many addresses could be called.
fn tried(seeds: Range<u64>) -> Result<[u64; 3], InvalidValue> {
    let grant = ServiceGrant::of(ServiceHost::parse(GRANTED)?)?;
    let grants = ServiceGrants::new(vec![grant.clone()]).map_err(|(_, error)| error)?;
    let mut found = [0; 3];
    for seed in seeds {
        let place = address(seed);
        if grant.permits(place) {
            assert!(!is_internal(place), "{seed}: {place}");
            found[2] += 1;
        }
        let (head, message) = call(seed);
        let Ok(call) = ServiceCall::parse(&head, message) else {
            continue;
        };
        let text = String::from_utf8_lossy(&head);
        if grants.get(call.service()).is_none() {
            found[1] += 1;
            continue;
        }
        found[0] += 1;
        assert_eq!(call.service().as_str(), GRANTED, "{seed}: {text}");
        assert_eq!(call.service().port(), 443, "{seed}: {text}");
        let path = call.path();
        let right = path.starts_with('/') && path.chars().all(|one| ('!'..='~').contains(&one));
        assert!(right && !path.contains('#'), "{seed}: {text}");
        for (name, value) in call.headers() {
            assert!(is_open(name.as_str()), "{seed}: {text}");
            assert!(!value.contains(['\r', '\n', '\0']), "{seed}: {text}");
        }
    }
    Ok(found)
}

#[test]
fn of_twenty_thousand_random_calls_none_gets_beyond_the_grant() {
    let found = tried(0..20_000).unwrap();
    // Each kind is among them, or the test would show little.
    assert!(found.iter().all(|count| *count > 100), "{found:?}");
}

mod functional {
    use std::thread;

    #[test]
    fn of_a_million_random_calls_none_gets_beyond_the_grant() {
        let share: u64 = if cfg!(debug_assertions) {
            5_000
        } else {
            125_000
        };
        thread::scope(|scope| {
            for part in 0..8 {
                scope.spawn(move || super::tried(part * share..(part + 1) * share).unwrap());
            }
        });
    }
}
