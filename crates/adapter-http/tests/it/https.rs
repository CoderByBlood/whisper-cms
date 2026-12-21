//! Contract tests of HTTPS (specs/019-ingress-controller contracts/http.md, Connections; FR-023, FR-025,
//! FR-027 to FR-029, FR-034, FR-043).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use adapter_http::{IngressRules, Limits, Listening, Server, ServingCertificates};
use application::certificates::{CertificateUse, Proof};
use application::serving::Answer;
use domain::address::HEALTH_ADDRESS;
use domain::configuration::BaseAddress;
use domain::ingress::{Network, TrustedProxies};
use domain::media::MediaType;
use rustls::version::{TLS12, TLS13};
use rustls::{AlertDescription, ProtocolVersion};
use testkit::certificates::TestAuthority;
use testkit::fakes::{FakeAnswers, Gate};
use testkit::http::Connection;

use crate::ingress::{address, invalid_requests, request};
use crate::support::{Encrypted, HOST, OTHER_HOST, Running, limits, rules};

const YEAR: Option<&str> = Some("max-age=31536000");

fn answers() -> FakeAnswers {
    FakeAnswers::default()
        .with("/", Answer::NoTheme { item: None })
        .with_file("/file", b"0123456789", MediaType::UNKNOWN)
        .failing("/failing")
}

/// The alert with which a handshake was refused.
fn alert(refused: &std::io::Error) -> Option<AlertDescription> {
    let inner = refused.get_ref().and_then(|error| error.downcast_ref());
    match inner {
        Some(rustls::Error::AlertReceived(alert)) => Some(*alert),
        _ => None,
    }
}

#[test]
fn the_site_is_served_with_both_versions_of_tls_that_are_safe() {
    let site = Encrypted::new(answers());
    for (version, named) in [
        (&TLS13, ProtocolVersion::TLSv1_3),
        (&TLS12, ProtocolVersion::TLSv1_2),
    ] {
        let client = site.authority.client(&[version], &[]).unwrap();
        let mut connection = Connection::encrypted(site.site.address, HOST, &client).unwrap();
        connection
            .send("GET /file HTTP/1.1\r\nHost: example.com\r\n\r\n")
            .unwrap();
        let reply = connection.answer().unwrap();
        assert_eq!(
            (reply.status, reply.body.as_slice()),
            (200, &b"0123456789"[..])
        );
        let session = connection.session().unwrap();
        assert_eq!(session.protocol_version(), Some(named));
        // Without a choice by the client, it is HTTP/1.1.
        assert_eq!(session.alpn_protocol(), None);
    }
}

#[test]
fn names_are_those_of_the_site_or_none() {
    let site = Encrypted::new(answers());
    for name in [HOST, OTHER_HOST, "EXAMPLE.com"] {
        assert!(site.connect(name).is_ok(), "{name}");
    }
    let refused = site.connect("other.example").unwrap_err();
    assert_eq!(alert(&refused), Some(AlertDescription::UnrecognisedName));
    // A client that uses an IP address sends no name, and is shown the certificate, which it refuses.
    let refused = site.connect("127.0.0.1").unwrap_err();
    assert_eq!(alert(&refused), None);
    assert!(refused.to_string().contains("certificate"), "{refused}");
}

#[test]
fn without_a_certificate_nobody_is_served() {
    let certificates = ServingCertificates::default();
    let authority = TestAuthority::new().unwrap();
    let site = Encrypted::with(certificates, authority, rules(), limits(), answers());
    let refused = site.connect(HOST).unwrap_err();
    assert_eq!(alert(&refused), Some(AlertDescription::InternalError));
}

#[test]
fn plain_http_at_the_encrypted_port_is_not_answered() {
    let site = Encrypted::new(answers());
    let mut connection = Connection::open(site.site.address).unwrap();
    connection
        .send("GET / HTTP/1.1\r\nHost: example.com\r\n\r\n")
        .unwrap();
    let rest = connection.rest().unwrap_or_default();
    // At most an alert of TLS.
    assert!(rest.is_empty() || rest[0] == 21, "{rest:?}");
    assert!(rest.len() <= 7);
    assert_eq!(site.site.asked(), 0);
}

/// A greeting for `version`, such as `[3, 1]` for TLS 1.0, that offers `suites`.
fn greeting(version: [u8; 2], suites: &[u16]) -> Vec<u8> {
    let extension = |number: u16, content: &[u8]| {
        let length = u16::try_from(content.len()).unwrap();
        [&number.to_be_bytes()[..], &length.to_be_bytes(), content].concat()
    };
    let extensions = [
        // The curves X25519 and P-256, and points written in full.
        extension(10, &[0, 4, 0, 29, 0, 23]),
        extension(11, &[1, 0]),
        // ECDSA and RSA with SHA-256.
        extension(13, &[0, 4, 4, 3, 4, 1]),
    ]
    .concat();
    let suites: Vec<u8> = suites
        .iter()
        .flat_map(|suite| suite.to_be_bytes())
        .collect();
    let body = [
        &version[..],
        &[7; 32],
        &[0],
        &u16::try_from(suites.len()).unwrap().to_be_bytes(),
        &suites,
        &[1, 0],
        &u16::try_from(extensions.len()).unwrap().to_be_bytes(),
        &extensions,
    ]
    .concat();
    let length = u32::try_from(body.len()).unwrap().to_be_bytes();
    let message = [&[1], &length[1..], &body].concat();
    let length = u16::try_from(message.len()).unwrap().to_be_bytes();
    [&[22, 3, 1], &length[..], &message].concat()
}

#[test]
fn old_versions_and_weak_methods_are_refused() {
    let site = Encrypted::new(answers());
    // ECDHE with ECDSA and AES-128-GCM: what a safe client offers.
    let safe = 0xc02b;
    let first = |greeting: &[u8]| {
        let mut connection = Connection::open(site.site.address).unwrap();
        connection.send_bytes(greeting).unwrap();
        connection.bytes(7).unwrap()
    };
    // The same greeting with TLS 1.2 is answered with a handshake, so it is the version that is refused.
    assert_eq!(first(&greeting([3, 3], &[safe]))[0], 22);
    for (version, suites, reason) in [
        ([3, 0], &[safe][..], "SSL 3"),
        ([3, 1], &[safe, 0xc009, 0x002f], "TLS 1.0"),
        ([3, 2], &[safe, 0xc009, 0x002f], "TLS 1.1"),
        ([3, 3], &[0x009c, 0x002f], "no forward secrecy"),
        ([3, 3], &[0xc009, 0xc023], "CBC"),
        ([3, 3], &[0xc007, 0x0005], "RC4"),
        ([3, 3], &[0x000a, 0xc008], "3DES"),
        ([3, 3], &[0x0001, 0xc006], "no encryption"),
        ([3, 3], &[0x0018, 0xc018], "no certificate"),
    ] {
        let answer = first(&greeting(version, suites));
        // A fatal alert.
        assert_eq!((answer[0], answer[5]), (21, 2), "{reason}");
    }
}

#[test]
fn nothing_may_be_sent_before_the_handshake_ends() {
    let site = Encrypted::new(answers());
    let mut client = (*site.client(&["http/1.1"])).clone();
    client.enable_early_data = true;
    let client = std::sync::Arc::new(client);
    let connect = || Connection::encrypted(site.site.address, HOST, &client).unwrap();
    let ask = |connection: &mut Connection| {
        connection
            .send("GET / HTTP/1.1\r\nHost: example.com\r\n\r\n")
            .unwrap();
        assert_eq!(connection.answer().unwrap().status, 503);
    };
    ask(&mut connect());
    let mut again = connect();
    ask(&mut again);
    let session = again.session().unwrap();
    assert_eq!(
        session.handshake_kind(),
        Some(rustls::HandshakeKind::Resumed)
    );
    assert!(!session.is_early_data_accepted());
}

#[test]
fn a_slow_greeting_is_closed_and_nobody_else_waits() {
    let short = Limits {
        handshake: Duration::from_millis(300),
        ..limits()
    };
    let site = Encrypted::by(rules(), short, answers());
    let started = Instant::now();
    let mut silent = Connection::open(site.site.address).unwrap();
    let mut half = Connection::open(site.site.address).unwrap();
    half.send_bytes(&greeting([3, 3], &[0xc02b])[..20]).unwrap();
    assert!(site.connect(HOST).is_ok());
    for connection in [&mut silent, &mut half] {
        assert_eq!(connection.rest().unwrap_or_default(), b"");
    }
    assert!(started.elapsed() >= Duration::from_millis(300));
}

#[test]
fn every_invalid_request_is_refused_over_https_too() {
    let site = Encrypted::new(answers());
    for (text, status) in invalid_requests() {
        assert_eq!(site.raw(&text).status, status, "{text:.80}");
    }
    assert_eq!(site.site.asked(), 0);
}

#[test]
fn other_hosts_are_misdirected_except_for_the_health() {
    let site = Encrypted::new(answers());
    let ask = |host: &str, target: &str| {
        site.raw(&request(
            &format!("GET {target} HTTP/1.1"),
            &[&format!("Host: {host}")],
        ))
    };
    for host in ["other.example", "192.0.2.1", "a.example.com", "[::1]"] {
        let reply = ask(host, "/");
        assert_eq!(reply.status, 421, "{host}");
        assert!(reply.text().contains("<h1>Misdirected request</h1>"));
        assert_eq!(reply.header("cache-control"), Some("no-store"));
        assert_eq!(ask(host, HEALTH_ADDRESS).status, 200, "{host}");
    }
    assert_eq!(site.raw("GET / HTTP/1.0\r\n\r\n").status, 421);
    assert_eq!(site.site.asked(), 0);
    for host in [
        "example.com",
        "EXAMPLE.COM",
        "example.com.",
        "example.com:8443",
    ] {
        assert_eq!(ask(host, "/").status, 503, "{host}");
    }
    // It comes after the headers, and before the length of the address.
    let long = request(
        &format!("GET {} HTTP/1.1", address(8_193)),
        &["Host: other.example"],
    );
    assert_eq!(site.raw(&long).status, 421);
    let twice = ["Host: other.example", "Range: a", "Range: b"];
    assert_eq!(site.raw(&request("GET / HTTP/1.1", &twice)).status, 400);
}

#[test]
fn an_additional_host_leads_to_the_site() {
    let site = Encrypted::new(answers());
    let ask = |line: &str| site.raw(&request(line, &["Host: www.example.com"]));
    for method in ["GET", "HEAD"] {
        let reply = ask(&format!("{method} /a/b?c=d HTTP/1.1"));
        assert_eq!(reply.status, 301);
        assert_eq!(
            reply.header("location"),
            Some("https://example.com/a/b?c=d")
        );
    }
    assert_eq!(ask("POST / HTTP/1.1").status, 405);
    assert_eq!(ask(&format!("GET {HEALTH_ADDRESS} HTTP/1.1")).status, 200);
    assert_eq!(site.site.asked(), 0);
}

#[test]
fn every_answer_tells_browsers_to_come_back_encrypted() {
    let site = Encrypted::new(answers());
    let host = "Host: example.com";
    for (line, headers, status) in [
        ("GET / HTTP/1.1", &[host][..], 503),
        ("HEAD / HTTP/1.1", &[host], 503),
        ("GET /file HTTP/1.1", &[host], 200),
        ("GET /file HTTP/1.1", &[host, "Range: bytes=0-1"], 206),
        ("GET /none HTTP/1.1", &[host], 404),
        ("GET /failing HTTP/1.1", &[host], 500),
        ("GET / HTTP/1.1", &[], 400),
        ("GET / HTTP/1.1", &["Host: other.example"], 421),
        ("GET / HTTP/1.1", &["Host: www.example.com"], 301),
        ("PUT / HTTP/1.1", &[host], 405),
        ("GET /_whisper/health HTTP/1.1", &[host], 200),
    ] {
        let reply = site.raw(&request(line, headers));
        assert_eq!(reply.status, status, "{line}");
        assert_eq!(reply.header("strict-transport-security"), YEAR, "{line}");
    }
}

#[test]
fn a_site_whose_address_is_not_encrypted_does_not_ask_for_it() {
    let plain = IngressRules {
        base_address: BaseAddress::parse("http://localhost:8080/").unwrap(),
        ..rules()
    };
    let site = Running::by(plain, limits(), answers());
    assert_eq!(site.get("/").header("strict-transport-security"), None);
    // Behind a proxy that encrypts, it does.
    let site = Running::by(rules(), limits(), answers());
    assert_eq!(site.get("/").header("strict-transport-security"), YEAR);
}

#[test]
fn a_proof_is_shown_to_an_authority_that_asks_for_it() {
    let site = Encrypted::new(answers());
    let authority = site.client(&["acme-tls/1"]);
    let ask = |name: &str| Connection::encrypted(site.site.address, name, &authority);
    let refused = ask(HOST).unwrap_err();
    assert_eq!(alert(&refused), Some(AlertDescription::UnrecognisedName));

    let pair = site.authority.valid(&[HOST]).unwrap();
    let expected = {
        use rustls::pki_types::{CertificateDer, pem::PemObject};
        CertificateDer::from_pem_slice(pair.chain().as_bytes()).unwrap()
    };
    let host = HOST.to_owned();
    site.certificates.prove(Proof::Tls { host, pair }).unwrap();
    let mut shown = ask(HOST).unwrap();
    let session = shown.session().unwrap();
    assert_eq!(session.alpn_protocol(), Some(&b"acme-tls/1"[..]));
    assert_eq!(session.peer_certificates().unwrap()[0], expected);
    // No request is taken there.
    let _ = shown.send("GET / HTTP/1.1\r\nHost: example.com\r\n\r\n");
    assert_eq!(shown.rest().unwrap_or_default(), b"");
    assert_eq!(site.site.asked(), 0);
    // Only for its name, and visitors see the certificate in use meanwhile.
    assert_eq!(
        alert(&ask(OTHER_HOST).unwrap_err()),
        Some(AlertDescription::UnrecognisedName)
    );
    let visitor = site.connect(HOST).unwrap();
    assert_ne!(
        visitor.session().unwrap().peer_certificates().unwrap()[0],
        expected
    );

    site.certificates.withdraw();
    assert!(ask(HOST).is_err());
}

#[test]
fn a_proof_that_cannot_be_read_is_refused_and_replaces_the_one_before() {
    let site = Encrypted::new(answers());
    let tls = |pair| Proof::Tls {
        host: HOST.to_owned(),
        pair,
    };
    let good = site.authority.valid(&[HOST]).unwrap();
    site.certificates.prove(tls(good)).unwrap();
    let bad = testkit::fakes::fake_pair(&[HOST], Default::default(), "a", "key").unwrap();
    assert!(site.certificates.prove(tls(bad)).is_err());
    let authority = site.client(&["acme-tls/1"]);
    assert!(Connection::encrypted(site.site.address, HOST, &authority).is_err());
}

#[test]
fn behind_a_proxy_only_the_proxy_and_this_machine_are_answered() {
    let Some(network) = testkit::http::network_address() else {
        eprintln!("this machine has no network, so nobody can stand in for another machine");
        return;
    };
    let trusting = |proxies: &[String]| {
        let networks = proxies.iter().map(|text| Network::parse(text).unwrap());
        let rules = IngressRules {
            trusted_proxies: TrustedProxies::new(networks.collect()).unwrap(),
            ..rules()
        };
        let everywhere = Listening::BehindProxy("0.0.0.0:0".parse().unwrap());
        Running::ruled(
            Server::bind(everywhere).unwrap(),
            limits(),
            rules,
            answers(),
        )
    };
    let get = |address: SocketAddr| testkit::http::get(address, "/").map(|reply| reply.status);
    for (proxies, answered) in [(vec![], false), (vec![network.to_string()], true)] {
        let site = trusting(&proxies);
        let port = site.address.port();
        assert_eq!(get(([127, 0, 0, 1], port).into()).unwrap(), 503);
        let other = SocketAddr::from((network, port));
        assert_eq!(get(other).is_ok(), answered);
        let mut connection = Connection::open(other).unwrap();
        if !answered {
            // Closed before anything was asked, and nothing sent.
            assert_eq!(connection.rest().unwrap_or_default(), b"");
            assert_eq!(site.asked(), 1);
        }
    }
}

#[test]
fn requests_over_https_finish_when_the_server_stops() {
    let gate = Gate::default();
    let site = Encrypted::new(answers().waiting("/slow", &gate));
    let mut slow = site.connect(HOST).unwrap();
    slow.send("GET /slow HTTP/1.1\r\nHost: example.com\r\n\r\n")
        .unwrap();
    gate.reached(1);
    site.site.stopper.stop();
    while Connection::open(site.site.address).is_ok() {}
    gate.open();
    assert_eq!(slow.answer().unwrap().status, 503);
    assert_eq!(site.site.stopped().closed, 0);
}
