//! Contract tests of the `[server]` local settings (specs/018-server-runtime
//! contracts/whisper-cli.md, FR-007).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use crate::support;

use application::configuration::{
    Invalid, Key, Node, Overrides, Position, ProblemCode, Value, validate_settings,
};
use domain::configuration::{InstanceSettings, ServerSettings};
use domain::notice::NoticeSender;
use domain::serving_way::{CertificateSource, HostName, HttpListen};
use support::{abs, entry, file, settings, table, text};

/// A settings file whose `server` table holds `entries`, read with `overrides`.
fn with_server(
    entries: Vec<(Key, Node)>,
    overrides: &Overrides,
) -> Result<InstanceSettings, Invalid> {
    let entries = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
        entry(3, "server", table(entries)),
    ];
    validate_settings(Some(&file(settings(), entries)), overrides)
}

/// The setting, code, message, and help of each problem.
fn problems(invalid: &Invalid) -> Vec<(String, ProblemCode, String, String)> {
    let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
    all.map(|p| {
        (
            p.setting.clone().unwrap_or_default(),
            p.code,
            p.message.clone(),
            p.help.clone().unwrap_or_default(),
        )
    })
    .collect()
}

#[test]
fn without_settings_the_server_is_reachable_from_this_machine_only() {
    let loaded = with_server(vec![], &Overrides::default()).unwrap();
    assert_eq!(loaded.server(), &ServerSettings::default());
}

#[test]
fn the_file_gives_the_address_and_the_environment_and_an_override_wins() {
    let entries = || {
        vec![
            entry(4, "listen", text("0.0.0.0:80")),
            entry(5, "environment", text("production")),
        ]
    };
    let shown = |overrides: &Overrides| {
        let loaded = with_server(entries(), overrides).unwrap();
        let server = loaded.server().clone();
        let environment = server.environment.map(|name| name.to_string());
        (server.listen.to_string(), environment)
    };
    let environment = |name: &str| Some(name.to_owned());
    assert_eq!(
        shown(&Overrides::default()),
        ("0.0.0.0:80".to_owned(), environment("production"))
    );
    let overrides = Overrides {
        listen: Some("[::1]:0".to_owned()),
        environment: Some("staging".to_owned()),
        ..Overrides::default()
    };
    assert_eq!(
        shown(&overrides),
        ("[::1]:0".to_owned(), environment("staging"))
    );
}

#[test]
fn every_refused_value_is_reported_where_it_was_given() {
    let invalid = with_server(
        vec![
            entry(4, "listen", text("localhost:80")),
            entry(5, "environment", text("Production")),
        ],
        &Overrides::default(),
    )
    .unwrap_err();
    let found = problems(&invalid);
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(found[0].0, "server.listen");
    assert_eq!(found[0].1, ProblemCode::InvalidValue);
    assert!(found[0].2.contains("an IP address and a port"), "{found:?}");
    assert_eq!(found[1].0, "server.environment");

    let wrong = with_server(
        vec![entry(4, "listen", Value::Integer(80))],
        &Overrides::default(),
    );
    assert_eq!(problems(&wrong.unwrap_err())[0].1, ProblemCode::WrongType);

    let overrides = Overrides {
        listen: Some("8080".to_owned()),
        environment: Some(String::new()),
        ..Overrides::default()
    };
    let found = problems(&with_server(vec![], &overrides).unwrap_err());
    assert_eq!(found[0].0, "server.listen");
    assert!(found[0].3.contains("WHISPER_LISTEN"), "{found:?}");
    assert!(found[1].3.contains("--environment"), "{found:?}");
}

/// The `trusted_proxies` of `values`, from line 7.
fn proxies(values: Vec<Value>) -> (Key, Node) {
    let nodes = values.into_iter().zip(7..).map(|(value, line)| Node {
        position: Position::new(line, 1),
        value,
    });
    entry(6, "trusted_proxies", Value::Array(nodes.collect()))
}

#[test]
fn the_machines_that_are_trusted_are_this_one_or_those_listed() {
    let trusted = |entries| {
        let loaded = with_server(entries, &Overrides::default()).unwrap();
        let trusted = loaded.server().trusted_proxies.clone();
        ["127.0.0.1", "10.1.2.3"].map(|address| trusted.trusts(address.parse().unwrap()))
    };
    assert_eq!(trusted(vec![]), [true, false]);
    assert_eq!(trusted(vec![proxies(vec![])]), [false, false]);
    let listed = vec![text("192.0.2.1"), text("10.0.0.0/8")];
    assert_eq!(trusted(vec![proxies(listed)]), [false, true]);
}

#[test]
fn every_machine_that_cannot_be_trusted_is_reported_at_its_place() {
    let refused = |entries| with_server(entries, &Overrides::default()).unwrap_err();
    let listed = vec![
        text("proxy.example.com"),
        text("192.0.2.1"),
        text("10.0.0.1/8"),
        Value::Integer(10),
    ];
    let invalid = refused(vec![proxies(listed)]);
    let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
    let found: Vec<_> = all
        .map(|problem| {
            assert_eq!(problem.setting.as_deref(), Some("server.trusted_proxies"));
            assert!(problem.help.is_some());
            assert!(!problem.message.contains("example"), "{problem:?}");
            (problem.position.unwrap().line, problem.code)
        })
        .collect();
    let invalid = ProblemCode::InvalidValue;
    assert_eq!(
        found,
        [(7, invalid), (9, invalid), (10, ProblemCode::WrongType)]
    );

    let many = refused(vec![proxies(vec![text("192.0.2.1"); 101])]);
    assert!(problems(&many)[0].2.contains("at most 100 entries"));
    let other = refused(vec![entry(6, "trusted_proxies", text("10.0.0.0/8"))]);
    assert_eq!(problems(&other)[0].1, ProblemCode::WrongType);
}

/// The table `name` of `server`, at line 20, with `entries`.
fn inner(name: &str, entries: Vec<(Key, Node)>) -> (Key, Node) {
    entry(20, name, table(entries))
}

/// The terms accepted or not, at line 21.
fn terms(accepted: bool) -> (Key, Node) {
    entry(21, "accept_terms", Value::Boolean(accepted))
}

/// What is wrong with `entries` of `server`: setting, code, and line.
fn wrong(entries: Vec<(Key, Node)>) -> Vec<(String, ProblemCode, u32)> {
    let invalid = with_server(entries, &Overrides::default()).unwrap_err();
    let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
    all.map(|p| {
        assert!(!p.message.contains("hunter2"), "{p:?}");
        let line = p.position.unwrap().line;
        (p.setting.clone().unwrap(), p.code, line)
    })
    .collect()
}

#[test]
fn a_server_says_how_it_reaches_its_visitors() {
    let loaded = |entries| {
        let loaded = with_server(entries, &Overrides::default()).unwrap();
        loaded.server().clone()
    };
    let server = loaded(vec![
        entry(6, "http_listen", text("0.0.0.0:80")),
        entry(7, "behind_proxy", Value::Boolean(true)),
        proxies(vec![]),
        entry(
            9,
            "additional_hosts",
            Value::Array(vec![Node {
                position: Position::new(9, 1),
                value: text("WWW.example.com"),
            }]),
        ),
        inner(
            "certificate",
            vec![
                entry(21, "chain", text("tls/chain.pem")),
                entry(22, "key", text(abs("/keys/key.pem"))),
            ],
        ),
    ]);
    let plain = "0.0.0.0:80".parse().unwrap();
    assert_eq!(server.http_listen, HttpListen::At(plain));
    assert!(server.behind_proxy);
    let hosts: Vec<&str> = server
        .additional_hosts
        .iter()
        .map(HostName::as_str)
        .collect();
    assert_eq!(hosts, ["www.example.com"]);
    let directory = settings();
    let directory = std::path::Path::new(directory).parent().unwrap();
    assert_eq!(
        server.certificate,
        Some(CertificateSource::Own {
            chain: directory.join("tls/chain.pem"),
            key: abs("/keys/key.pem").into(),
        })
    );
    let off = loaded(vec![entry(6, "http_listen", text("off"))]);
    assert_eq!(off.http_listen, HttpListen::Off);
}

#[test]
fn an_automatic_certificate_needs_only_the_terms() {
    let automatic = |entries: Vec<(Key, Node)>| {
        let loaded = with_server(
            vec![inner("automatic_certificate", entries)],
            &Overrides::default(),
        );
        match loaded.unwrap().server().certificate.clone() {
            Some(CertificateSource::Automatic(automatic)) => automatic,
            _ => panic!("not an automatic certificate"),
        }
    };
    let least = automatic(vec![terms(true)]);
    assert_eq!(
        least.authority.as_str(),
        "https://acme-v02.api.letsencrypt.org/directory"
    );
    assert_eq!((least.contact, least.authority_root), (None, None));
    let most = automatic(vec![
        terms(true),
        entry(22, "contact", text("me@example.com")),
        entry(23, "authority", text("https://acme.example/dir")),
        entry(24, "authority_root", text(abs("/root.pem"))),
    ]);
    assert_eq!(most.contact.unwrap().as_str(), "me@example.com");
    assert_eq!(most.authority.as_str(), "https://acme.example/dir");
    assert_eq!(most.authority_root, Some(abs("/root.pem").into()));
}

#[test]
fn every_mistake_in_a_certificate_is_reported_at_its_place() {
    const OWN: &str = "server.certificate";
    const AUTOMATIC: &str = "server.automatic_certificate";
    let named = |table: &str, name: &str| format!("{table}.{name}");
    let missing = ProblemCode::MissingSetting;
    let invalid = ProblemCode::InvalidValue;
    let kind = ProblemCode::WrongType;
    assert_eq!(
        wrong(vec![inner("certificate", vec![])]),
        [
            (named(OWN, "chain"), missing, 20),
            (named(OWN, "key"), missing, 20)
        ]
    );
    assert_eq!(
        wrong(vec![inner(
            "certificate",
            vec![
                entry(21, "chain", text("")),
                entry(22, "key", Value::Integer(1))
            ],
        )]),
        [
            (named(OWN, "chain"), invalid, 21),
            (named(OWN, "key"), kind, 22)
        ]
    );
    assert_eq!(
        wrong(vec![entry(8, "certificate", text("chain.pem"))]),
        [(OWN.to_owned(), kind, 8)]
    );
    assert_eq!(
        wrong(vec![inner("automatic_certificate", vec![])]),
        [(named(AUTOMATIC, "accept_terms"), missing, 20)]
    );
    assert_eq!(
        wrong(vec![inner(
            "automatic_certificate",
            vec![
                entry(21, "accept_terms", text("yes")),
                entry(22, "contact", text("hunter2")),
                entry(23, "authority", text("http://hunter2.example/")),
                entry(24, "authority_root", text("")),
            ],
        )]),
        [
            (named(AUTOMATIC, "accept_terms"), kind, 21),
            (named(AUTOMATIC, "contact"), invalid, 22),
            (named(AUTOMATIC, "authority"), invalid, 23),
            (named(AUTOMATIC, "authority_root"), invalid, 24),
        ]
    );
    assert_eq!(
        wrong(vec![
            inner(
                "certificate",
                vec![entry(21, "chain", text("c")), entry(22, "key", text("k"))],
            ),
            entry(30, "automatic_certificate", table(vec![terms(true)])),
        ]),
        [(AUTOMATIC.to_owned(), invalid, 30)]
    );
}

#[test]
fn terms_that_are_not_accepted_are_refused_with_where_to_read_them() {
    let entries = vec![inner("automatic_certificate", vec![terms(false)])];
    let found = problems(&with_server(entries, &Overrides::default()).unwrap_err());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, ProblemCode::InvalidValue);
    assert!(
        found[0].3.contains("https://letsencrypt.org/repository/"),
        "{found:?}"
    );
}

#[test]
fn every_mistake_in_the_hosts_and_the_plain_port_is_reported_at_its_place() {
    let hosts = |values: Vec<Value>| {
        let nodes = values.into_iter().zip(10..).map(|(value, line)| Node {
            position: Position::new(line, 1),
            value,
        });
        entry(9, "additional_hosts", Value::Array(nodes.collect()))
    };
    let invalid = ProblemCode::InvalidValue;
    let name = || "server.additional_hosts".to_owned();
    assert_eq!(
        wrong(vec![hosts(vec![
            text("a.test"),
            text("*.a.test"),
            text("192.0.2.1")
        ])]),
        [(name(), invalid, 11), (name(), invalid, 12)]
    );
    assert_eq!(
        wrong(vec![hosts(vec![
            text("a.test"),
            text("b.test"),
            text("A.test")
        ])]),
        [(name(), invalid, 12)]
    );
    let many = (0..100).map(|n| text(&format!("h{n}.test"))).collect();
    assert_eq!(wrong(vec![hosts(many)]), [(name(), invalid, 9)]);
    let most = (0..99).map(|n| text(&format!("h{n}.test"))).collect();
    assert!(with_server(vec![hosts(most)], &Overrides::default()).is_ok());
    assert_eq!(
        wrong(vec![
            entry(6, "http_listen", text("80")),
            entry(7, "behind_proxy", text("yes")),
        ]),
        [
            ("server.http_listen".to_owned(), invalid, 6),
            ("server.behind_proxy".to_owned(), ProblemCode::WrongType, 7),
        ]
    );
}

/// The setting, code, line, and help of a problem.
type Found = (String, ProblemCode, u32, String);

/// What `[server.notices]` with these entries is, with a `repository` or without.
fn notices(
    entries: Vec<(Key, Node)>,
    repository: bool,
) -> Result<Option<NoticeSender>, Vec<Found>> {
    let mut all = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
        entry(5, "server", table(vec![inner("notices", entries)])),
    ];
    if repository {
        all.push(entry(3, "repository", text("https://git.test/site.git")));
    }
    let loaded = validate_settings(Some(&file(settings(), all)), &Overrides::default());
    let place = |invalid: Invalid| {
        let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
        all.map(|p| {
            let line = p.position.map_or(0, |position| position.line);
            let help = p.help.clone().unwrap_or_default();
            (p.setting.clone().unwrap_or_default(), p.code, line, help)
        })
        .collect()
    };
    loaded.map(|loaded| loaded.server().notices).map_err(place)
}

#[test]
fn the_host_that_sends_notices_is_named_and_needs_a_repository() {
    for sender in NoticeSender::ALL {
        let from = || vec![entry(7, "from", text(sender.as_str()))];
        assert_eq!(notices(from(), true), Ok(Some(sender)));
        let found = notices(from(), false).unwrap_err();
        let [(setting, code, _, help)] = found.as_slice() else {
            return assert_eq!(found, []);
        };
        assert_eq!(setting, "server.notices");
        assert_eq!(*code, ProblemCode::InvalidValue);
        assert!(help.contains("`repository`"), "{help}");
    }
    let from = |value: Value| notices(vec![entry(7, "from", value)], true).unwrap_err();
    let name = || "server.notices.from".to_owned();
    let invalid = ProblemCode::InvalidValue;
    let near = "did you mean `github`?".to_owned();
    assert_eq!(from(text("GitHub")), [(name(), invalid, 7, near.clone())]);
    assert_eq!(from(text("githib")), [(name(), invalid, 7, near)]);
    let help = "name the host of the repository; others sign as `github` does".to_owned();
    assert_eq!(from(text("svn")), [(name(), invalid, 7, help)]);
    let wrong = from(Value::Integer(1));
    assert_eq!((wrong.len(), wrong[0].1), (1, ProblemCode::WrongType));
    assert_eq!(ServerSettings::default().notices, None);
}
