//! Contract tests of how a server reaches its visitors (specs/019-ingress-controller
//! contracts/configuration.md, Combinations).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::path::PathBuf;

use domain::configuration::{BaseAddress, InvalidValue, ServerSettings};
use domain::ingress::TrustedProxies;
use domain::serving_way::{
    AuthorityAddress, AutomaticCertificate, CertificateSource, ContactAddress, HostName, HostRole,
    HttpListen, LoopbackAddress, ServingWay, SiteHosts, WayProblem,
};

fn at(address: &str) -> SocketAddr {
    address.parse().unwrap()
}

fn base(address: &str) -> BaseAddress {
    BaseAddress::parse(address).unwrap()
}

fn host(name: &str) -> HostName {
    HostName::parse(name).unwrap()
}

fn own() -> CertificateSource {
    CertificateSource::Own {
        chain: PathBuf::from("/chain.pem"),
        key: PathBuf::from("/key.pem"),
    }
}

fn automatic() -> CertificateSource {
    CertificateSource::Automatic(AutomaticCertificate::default())
}

#[test]
fn a_host_name_is_kept_in_the_form_that_dns_uses() {
    let parsed = |name: &str| HostName::parse(name).map(|name| name.as_str().to_owned());
    for (given, kept) in [
        ("example.com", "example.com"),
        ("WWW.Example.COM", "www.example.com"),
        ("bücher.example", "xn--bcher-kva.example"),
        ("localhost", "localhost"),
    ] {
        assert_eq!(parsed(given).as_deref(), Ok(kept));
    }
    assert_eq!(parsed(""), Err(InvalidValue::Empty));
    let long = format!("{}.example", "a".repeat(64));
    let many = vec!["abcdefg"; 32].join(".");
    for refused in [
        "*.example.com",
        "192.0.2.1",
        "[::1]",
        "https://example.com",
        "example.com:443",
        "a..b",
        "-a.example",
        "a-.example",
        "a_b.example",
        "example.com.",
        "a b",
        &long,
        &many,
    ] {
        assert!(
            matches!(parsed(refused), Err(InvalidValue::Malformed { .. })),
            "{refused}"
        );
    }
}

#[test]
fn an_authority_is_asked_over_https_only() {
    assert_eq!(
        AuthorityAddress::default().as_str(),
        "https://acme-v02.api.letsencrypt.org/directory"
    );
    let address = "https://acme.example:14000/dir";
    assert_eq!(AuthorityAddress::parse(address).unwrap().as_str(), address);
    for (refused, why) in [
        (
            "http://acme.example/dir",
            InvalidValue::Scheme {
                allowed: &["https"],
            },
        ),
        ("https://me@acme.example/", InvalidValue::Credentials),
        ("https://:x@acme.example/", InvalidValue::Credentials),
    ] {
        assert_eq!(AuthorityAddress::parse(refused), Err(why));
    }
    assert!(matches!(
        AuthorityAddress::parse("acme.example"),
        Err(InvalidValue::Malformed { .. })
    ));
}

#[test]
fn a_contact_is_an_e_mail_address() {
    let address = "first.last+site@example.com";
    assert_eq!(ContactAddress::parse(address).unwrap().as_str(), address);
    let long = format!("{}@example.com", "a".repeat(65));
    for refused in [
        "",
        "example.com",
        "@example.com",
        "a@",
        "mailto:a@example.com",
        "a b@example.com",
        "a,b@example.com",
        "a?b@example.com",
        &long,
    ] {
        assert!(ContactAddress::parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn a_host_is_the_sites_an_additional_one_or_unknown() {
    let hosts = SiteHosts::new(
        &base("https://Example.com:8443/blog"),
        vec![host("www.a.test")],
    );
    for (name, role) in [
        ("example.com", HostRole::Site),
        ("EXAMPLE.com.", HostRole::Site),
        ("www.a.test", HostRole::Additional),
        ("WWW.a.test", HostRole::Additional),
        ("a.test", HostRole::Unknown),
        ("example.com..", HostRole::Unknown),
        ("", HostRole::Unknown),
    ] {
        assert_eq!(hosts.role(name), role, "{name}");
    }
    let names: Vec<&str> = hosts.names().collect();
    assert_eq!(names, ["example.com", "www.a.test"]);
    let address = SiteHosts::new(&base("https://[::1]/"), vec![]);
    assert_eq!(address.role("[::1]"), HostRole::Site);
    assert_eq!(address.names().collect::<Vec<_>>(), ["::1"]);
}

#[test]
fn a_base_address_tells_its_host_origin_and_whether_it_is_encrypted() {
    let address = base("https://Example.com:8443/blog");
    assert_eq!(address.host(), "example.com");
    assert_eq!(address.origin(), "https://example.com:8443");
    assert!(address.is_encrypted());
    assert_eq!(
        base("https://example.com:443/").origin(),
        "https://example.com"
    );
    assert!(!base("http://example.com/").is_encrypted());
}

#[test]
fn only_addresses_of_this_machine_are_loopback() {
    for (address, loopback) in [
        ("127.0.0.1:80", true),
        ("127.9.9.9:80", true),
        ("[::1]:80", true),
        ("[::ffff:127.0.0.1]:80", true),
        ("0.0.0.0:80", false),
        ("[::]:80", false),
        ("192.168.1.2:80", false),
    ] {
        let address = at(address);
        let made = LoopbackAddress::new(address).map(LoopbackAddress::get);
        assert_eq!(made, loopback.then_some(address));
    }
}

/// Every setting that matters, in every combination.
fn combinations() -> impl Iterator<Item = (ServerSettings, BaseAddress)> {
    let listens = [
        "127.0.0.1:8080",
        "[::1]:443",
        "127.0.0.1:0",
        "0.0.0.0:443",
        "192.0.2.1:8080",
        "[::]:0",
    ];
    let certificates = || [None, Some(own()), Some(automatic())];
    let plain = ["0.0.0.0:80", "127.0.0.1:80", "0.0.0.0:443"];
    let https = [HttpListen::Default, HttpListen::Off]
        .into_iter()
        .chain(plain.map(|address| HttpListen::At(at(address))))
        .collect::<Vec<_>>();
    let hosts = [
        vec![],
        vec![host("www.example.com")],
        vec![host("example.com")],
    ];
    let bases = [
        "https://example.com/",
        "http://example.com/",
        "https://192.0.2.1/",
    ];
    let mut all = Vec::new();
    for listen in listens {
        for certificate in certificates() {
            for http_listen in &https {
                for behind_proxy in [false, true] {
                    for additional_hosts in &hosts {
                        for address in bases {
                            all.push((
                                ServerSettings {
                                    listen: at(listen),
                                    certificate: certificate.clone(),
                                    http_listen: *http_listen,
                                    behind_proxy,
                                    additional_hosts: additional_hosts.clone(),
                                    ..ServerSettings::default()
                                },
                                base(address),
                            ));
                        }
                    }
                }
            }
        }
    }
    all.into_iter()
}

#[test]
fn no_combination_of_settings_serves_others_in_plain_text() {
    let mut ways = [0_usize; 4];
    for (settings, base) in combinations() {
        let others = !settings.listen.ip().is_loopback();
        let encrypts = settings.certificate.is_some();
        let way = ServingWay::of(&settings, &base);
        let shown = format!("{settings:?} {} {way:?}", base.as_str());
        match way {
            Ok(ServingWay::SameMachine { listen }) => {
                ways[0] += 1;
                assert_eq!(listen.get(), settings.listen);
                assert!(!others && !encrypts, "{shown}");
            }
            Ok(ServingWay::Encrypted {
                listen,
                source,
                hosts,
                http_listen,
            }) => {
                ways[1] += 1;
                assert_eq!(
                    (listen, Some(source)),
                    (settings.listen, settings.certificate)
                );
                assert!(!settings.behind_proxy && base.is_encrypted(), "{shown}");
                assert_ne!(http_listen, Some(listen), "{shown}");
                assert_eq!(
                    hosts.role("example.com") == HostRole::Site,
                    base.host() == "example.com"
                );
            }
            Ok(ServingWay::BehindProxy { listen, proxies }) => {
                ways[2] += 1;
                assert_eq!(listen, settings.listen);
                assert_eq!(proxies, TrustedProxies::default());
                assert!(others && settings.behind_proxy && !encrypts, "{shown}");
                assert!(base.is_encrypted(), "{shown}");
            }
            Err(problems) => {
                ways[3] += 1;
                assert!(!problems.is_empty(), "{shown}");
                // The one rule that safety depends on, stated on its own.
                let open = others && !encrypts && !settings.behind_proxy;
                let unencrypted = WayProblem::Unencrypted {
                    listen: settings.listen,
                };
                assert_eq!(problems.contains(&unencrypted), open, "{shown}");
            }
        }
    }
    assert!(ways.iter().all(|count| *count > 0), "{ways:?}");
}

/// The names of the problems with a server that listens at `listen`, changed by `change`.
fn refused(listen: &str, address: &str, change: fn(&mut ServerSettings)) -> Vec<&'static str> {
    let mut settings = ServerSettings {
        listen: at(listen),
        ..ServerSettings::default()
    };
    change(&mut settings);
    ServingWay::of(&settings, &base(address)).map_or_else(
        |problems| problems.into_iter().map(WayProblem::kind).collect(),
        |_| vec![],
    )
}

#[test]
fn every_mistake_is_named_and_all_at_once() {
    const HERE: &str = "127.0.0.1:8443";
    const OPEN: &str = "0.0.0.0:443";
    const SITE: &str = "https://example.com/";
    let none: [&str; 0] = [];
    assert_eq!(refused(HERE, "http://localhost/", |_| {}), none);
    assert_eq!(refused(OPEN, SITE, |_| {}), ["unencrypted"]);
    assert_eq!(
        refused(OPEN, "http://example.com/", |s| s.behind_proxy = true),
        ["base_address_insecure"]
    );
    assert_eq!(
        refused(HERE, "http://example.com/", |s| s.certificate = Some(own())),
        ["base_address_insecure"]
    );
    assert_eq!(
        refused(OPEN, SITE, |s| {
            s.behind_proxy = true;
            s.certificate = Some(own());
        }),
        ["proxy_and_certificate"]
    );
    let automatically = |s: &mut ServerSettings| s.certificate = Some(automatic());
    assert_eq!(refused(OPEN, SITE, automatically), none);
    assert_eq!(
        refused(OPEN, "https://192.0.2.1/", automatically),
        ["host_not_nameable"]
    );
    assert_eq!(
        refused(OPEN, "https://localhost/", automatically),
        ["host_not_nameable"]
    );
    assert_eq!(
        refused(HERE, SITE, |s| {
            s.http_listen = HttpListen::At(at("127.0.0.1:80"));
            s.additional_hosts = vec![host("www.example.com")];
        }),
        ["no_effect", "no_effect"]
    );
    assert_eq!(
        refused(OPEN, SITE, |s| {
            s.certificate = Some(own());
            s.http_listen = HttpListen::At(at(OPEN));
            s.additional_hosts = vec![host("example.com")];
        }),
        ["same_port", "host_twice"]
    );
    assert_eq!(
        refused(OPEN, "http://example.com/", |_| {}),
        ["unencrypted", "base_address_insecure"]
    );
    // The first message names every way to go on.
    let said = WayProblem::Unencrypted { listen: at(OPEN) }.to_string();
    for way in [
        "accept_terms",
        "server.certificate",
        "behind_proxy",
        "127.0.0.1",
    ] {
        assert!(said.contains(way), "{said}");
    }
}

#[test]
fn plain_http_is_answered_at_port_80_beside_443_unless_set_otherwise() {
    let of = |listen: &str, http_listen| {
        let settings = ServerSettings {
            listen: at(listen),
            http_listen,
            certificate: Some(own()),
            ..ServerSettings::default()
        };
        match ServingWay::of(&settings, &base("https://example.com/")) {
            Ok(ServingWay::Encrypted { http_listen, .. }) => http_listen,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        of("0.0.0.0:443", HttpListen::Default),
        Some(at("0.0.0.0:80"))
    );
    assert_eq!(of("[::]:443", HttpListen::Default), Some(at("[::]:80")));
    assert_eq!(of("0.0.0.0:8443", HttpListen::Default), None);
    assert_eq!(of("0.0.0.0:443", HttpListen::Off), None);
    let there = at("0.0.0.0:8080");
    assert_eq!(of("0.0.0.0:443", HttpListen::At(there)), Some(there));
}
