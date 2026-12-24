//! Contract tests of what plugins declare of the services they call, and what a site grants of them
//! (specs/028-outbound-network data-model.md `ServiceHost`, `Service`, `Services`, `KeyNeed`,
//! `ServiceGrant`, `ServiceGrants`; contracts/configuration.md).

use std::net::IpAddr;

use domain::configuration::InvalidValue;
use domain::extension::ShownText;
use domain::policy::ExtensionId;
use domain::secrets::SecretName;
use domain::service::{
    HostName, KeyKind, Service, ServiceField, ServiceGrant, ServiceGrants, ServiceHost, Services,
    WrittenKey, WrittenService, WrittenUser,
};

const BEARER: WrittenKey<'_> = WrittenKey {
    bearer: Some("mail"),
    header: None,
    user: None,
    secret: None,
};

#[expect(
    clippy::expect_used,
    reason = "a test helper: a failure fails the test"
)]
fn host(text: &str) -> ServiceHost {
    ServiceHost::parse(text).expect("a right host")
}

/// Where the problems of a service are.
fn problems(written: &WrittenService<'_>) -> Vec<&'static str> {
    let problems = Service::read(written).err().unwrap_or_default();
    problems.iter().map(|one| one.at.as_str()).collect()
}

fn with_key(key: WrittenKey<'_>) -> WrittenService<'_> {
    WrittenService {
        key: Some(key),
        ..WrittenService::default()
    }
}

#[test]
fn a_host_is_a_name_or_an_address_with_a_port() {
    let long = format!("{}.example", "a".repeat(63));
    let longest = format!("{0}.{0}.{0}.{1}", "a".repeat(63), "b".repeat(61));
    for (text, name, port, internal) in [
        ("api.mail.example", "api.mail.example", 443, false),
        ("pay.example:8443", "pay.example", 8443, false),
        ("pay.example:1", "pay.example", 1, false),
        ("pay.example:65535", "pay.example", 65_535, false),
        ("xn--bcher-kva.example", "xn--bcher-kva.example", 443, false),
        ("0.example", "0.example", 443, false),
        (&long, &long, 443, false),
        (&longest, &longest, 443, false),
        ("localhost", "localhost", 443, true),
        ("mailer:8025", "mailer", 8025, true),
        ("10.0.0.7:8025", "10.0.0.7", 8025, true),
        ("9.9.9.9", "9.9.9.9", 443, true),
        ("[::1]:80", "::1", 80, true),
        ("[2001:db8::7]", "2001:db8::7", 443, true),
    ] {
        let read = host(text);
        assert_eq!(
            (
                read.as_str(),
                read.to_string(),
                read.port(),
                read.needs_internal()
            ),
            (text, text.to_owned(), port, internal)
        );
        let written = match read.name() {
            HostName::Name(name) => name.to_owned(),
            HostName::Address(address) => address.to_string(),
        };
        assert_eq!(written, name);
    }
    let address: IpAddr = "::1".parse().unwrap();
    assert_eq!(host("[::1]:80").name(), HostName::Address(address));
}

#[test]
fn the_usual_port_is_the_same_host() {
    let one = host("pay.example:443");
    assert_eq!(one, host("pay.example"));
    assert_eq!(one.as_str(), "pay.example");
    assert_eq!(host("[::1]:443").as_str(), "[::1]");
}

#[test]
fn what_is_no_host_is_refused() {
    let long_label = format!("{}.example", "a".repeat(64));
    let long_name = format!("{0}.{0}.{0}.{1}", "a".repeat(63), "b".repeat(62));
    for bad in [
        "",
        ".",
        ":443",
        "Api.mail.example",
        "*.mail.example",
        "mail.example.",
        ".mail.example",
        "mail..example",
        "-mail.example",
        "mail-.example",
        "ma_il.example",
        "ma il.example",
        "bücher.example",
        "user@mail.example",
        "https://mail.example",
        "mail.example/path",
        "mail.example?q",
        "mail.example#f",
        "mail.example\\f",
        "mail.example\n",
        "mail.example:",
        "mail.example:0",
        "mail.example:080",
        "mail.example:+80",
        "mail.example:65536",
        "mail.example:99999999999",
        "mail.example:80:80",
        // Some programs read these as addresses.
        "127.1",
        "2130706433",
        "0x7f.0.0.1",
        "0x7f000001",
        "127.0.0.01",
        "1.2.3.4.5",
        "256.0.0.1",
        "mail.example.0x1",
        "mail.example.12",
        "::1",
        "[::1",
        "::1]",
        "[::1]80",
        "[127.0.0.1]",
        "[mail.example]",
        // Another way to write an address that is there already.
        "[0:0:0:0:0:0:0:1]",
        "[2001:DB8::7]",
        "[fe80::1%en0]",
        &long_label,
        &long_name,
    ] {
        assert!(
            matches!(ServiceHost::parse(bad), Err(InvalidValue::Malformed { .. })),
            "{bad}"
        );
    }
}

#[test]
fn a_service_has_a_description_a_key_and_may_be_waited_for() {
    let service = Service::read(&WrittenService {
        description: Some("Sends the confirmation."),
        key: Some(BEARER),
        waits: true,
    })
    .unwrap();
    let key = service.key().unwrap();
    assert_eq!(
        service.description().map(ShownText::as_str),
        Some("Sends the confirmation.")
    );
    assert_eq!((&key.by, key.secret.as_str()), (&KeyKind::Bearer, "mail"));
    assert_eq!(key.by.header(), "authorization");
    assert_eq!(key.to_string(), r#"{ bearer = "mail" }"#);
    assert!(service.waits());

    let plain = Service::read(&WrittenService::default()).unwrap();
    assert_eq!(
        (plain.description(), plain.key(), plain.waits()),
        (None, None, false)
    );
}

#[test]
fn a_description_has_at_most_500_characters() {
    for (length, right) in [(500, true), (501, false)] {
        let text = "é".repeat(length);
        let written = WrittenService {
            description: Some(&text),
            ..WrittenService::default()
        };
        assert_eq!(Service::read(&written).is_ok(), right, "{length}");
    }
    let written = WrittenService {
        description: Some("a\u{202e}b"),
        key: Some(WrittenKey::default()),
        waits: false,
    };
    assert_eq!(problems(&written), ["description", "key"]);
    let problems = Service::read(&written).unwrap_err();
    assert!(problems[0].to_string().starts_with("`description` must "));
    assert_eq!(
        ServiceField::ALL.map(ServiceField::as_str),
        ["description", "key", "wait"]
    );
}

#[test]
fn a_key_is_sent_in_one_of_three_ways() {
    let header = WrittenKey {
        header: Some("X-Api-Key"),
        secret: Some("payments"),
        ..WrittenKey::default()
    };
    let user = WrittenKey {
        user: Some(WrittenUser("api")),
        secret: Some("payments"),
        ..WrittenKey::default()
    };
    for (written, text, sent) in [
        (
            header,
            r#"{ header = "x-api-key", secret = "payments" }"#,
            "x-api-key",
        ),
        (
            user,
            r#"{ user = "api", secret = "payments" }"#,
            "authorization",
        ),
    ] {
        let service = Service::read(&with_key(written)).unwrap();
        let key = service.key().unwrap();
        assert_eq!((key.to_string().as_str(), key.by.header()), (text, sent));
    }
    for wrong in [
        WrittenKey::default(),
        WrittenKey {
            secret: Some("payments"),
            ..WrittenKey::default()
        },
        WrittenKey {
            secret: Some("payments"),
            ..BEARER
        },
        WrittenKey {
            bearer: Some("Not a name"),
            ..WrittenKey::default()
        },
        WrittenKey {
            bearer: Some("mail"),
            ..header
        },
        WrittenKey {
            user: Some(WrittenUser("api")),
            ..header
        },
        WrittenKey {
            secret: None,
            ..header
        },
        WrittenKey {
            secret: Some("Payments"),
            ..header
        },
        WrittenKey {
            header: Some("X Api"),
            ..header
        },
        WrittenKey {
            secret: None,
            ..user
        },
    ] {
        assert_eq!(problems(&with_key(wrong)), ["key"], "{wrong:?}");
    }
}

#[test]
fn a_user_has_1_to_128_visible_characters_without_a_colon() {
    let longest = "u".repeat(128);
    let long = "u".repeat(129);
    let read = |name| {
        let key = WrittenKey {
            user: Some(WrittenUser(name)),
            secret: Some("payments"),
            ..WrittenKey::default()
        };
        Service::read(&with_key(key))
    };
    for good in ["a", r#"a"b\c"#, &longest] {
        let service = read(good).unwrap();
        let by = service.key().map(|key| key.by.clone());
        assert_eq!(by, Some(KeyKind::User(good.to_owned())));
    }
    // It is written so that a manifest can hold it.
    let quoted = read(r#"a"b\c"#).unwrap().key().unwrap().to_string();
    assert_eq!(quoted, r#"{ user = "a\"b\\c", secret = "payments" }"#);
    for bad in ["", "a:b", "a b", "é", "a\n", &long] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

#[test]
fn a_key_is_never_sent_in_a_header_that_no_plugin_may_set() {
    for refused in [
        "host",
        "Connection",
        "keep-alive",
        "content-length",
        "transfer-encoding",
        "te",
        "trailer",
        "upgrade",
        "expect",
        "http2-settings",
        "accept-encoding",
        "user-agent",
        "via",
        "forwarded",
        "X-Forwarded-For",
        "x-forwarded-anything",
        "Proxy-Authorization",
        "proxy-connection",
        "x-real-ip",
    ] {
        let key = WrittenKey {
            header: Some(refused),
            secret: Some("payments"),
            ..WrittenKey::default()
        };
        assert_eq!(problems(&with_key(key)), ["key"], "{refused}");
    }
}

#[test]
fn a_plugin_has_at_most_20_services_in_the_order_of_their_names() {
    let some = |count: usize| {
        let all = (0..count).rev();
        let all = all.map(|n| (host(&format!("s{n:02}.example")), Service::default()));
        Services::new(all.collect())
    };
    let services = some(20).unwrap();
    assert_eq!((services.all().len(), services.is_empty()), (20, false));
    assert_eq!(services.position(&host("s00.example")), Some(0));
    assert_eq!(services.position(&host("s19.example")), Some(19));
    assert_eq!(services.position(&host("s20.example")), None);
    assert_eq!(some(21), Err(InvalidValue::TooMany { max: 20 }));
    assert!(Services::default().is_empty());

    // As texts are ordered, so that every SDK finds the same order.
    let mixed = [
        "b.example",
        "a.example:8443",
        "a.example",
        "[::1]",
        "10.0.0.1",
    ];
    let mixed = mixed.map(|text| (host(text), Service::default()));
    let mixed = Services::new(mixed.into_iter().collect()).unwrap();
    let names: Vec<_> = mixed.all().keys().map(ServiceHost::as_str).collect();
    assert_eq!(
        names,
        [
            "10.0.0.1",
            "[::1]",
            "a.example",
            "a.example:8443",
            "b.example"
        ]
    );
}

#[test]
fn the_secrets_of_services_are_the_plugins_own() {
    let id = ExtensionId::parse("acme/shop").unwrap();
    let keyed = Service::read(&with_key(BEARER)).unwrap();
    let services = Services::new(
        [
            (host("a.example"), keyed.clone()),
            (host("b.example"), keyed),
            (host("c.example"), Service::default()),
        ]
        .into(),
    )
    .unwrap();
    let secrets = services.secrets(&id).unwrap();
    let secrets: Vec<_> = secrets
        .iter()
        .map(|(label, name)| (label.as_str(), name.as_str()))
        .collect();
    assert_eq!(secrets, [("mail", "plugin.acme.shop.mail")]);

    let long = format!("{}/{}", "a".repeat(64), "b".repeat(64));
    let long = ExtensionId::parse(&long).unwrap();
    let label = SecretName::MAX;
    let (at, error) = services.secrets(&long).unwrap_err();
    assert_eq!(at, host("a.example"));
    assert!(matches!(error, InvalidValue::TooLong { max, .. } if max == label));
}

#[test]
fn only_an_internal_grant_reaches_internal_addresses() {
    let public: IpAddr = "9.9.9.9".parse().unwrap();
    let private: IpAddr = "10.0.0.7".parse().unwrap();
    let plain = ServiceGrant::of(host("api.mail.example")).unwrap();
    assert!(plain.encrypted() && !plain.internal() && !plain.wait());
    assert!(plain.permits(public) && !plain.permits(private));

    let internal = ServiceGrant::new(host("mailer:8025"), true, false, true).unwrap();
    assert!(!internal.encrypted() && internal.internal() && internal.wait());
    assert!(internal.permits(public) && internal.permits(private));
    assert_eq!(internal.host(), &host("mailer:8025"));

    // Without encryption anybody on the way reads the key.
    assert!(ServiceGrant::new(host("api.mail.example"), false, false, false).is_err());
    for needs in ["mailer", "localhost", "9.9.9.9", "[::1]"] {
        assert!(ServiceGrant::of(host(needs)).is_err(), "{needs}");
        assert!(ServiceGrant::new(host(needs), true, true, false).is_ok());
    }
}

#[test]
fn a_grant_names_each_host_once() {
    let some = |count: usize| {
        let all = (0..count).map(|n| ServiceGrant::of(host(&format!("s{n}.example"))));
        ServiceGrants::new(all.collect::<Result<_, _>>()?).map_err(|(_, error)| error)
    };
    let grants = some(20).unwrap();
    assert_eq!((grants.iter().count(), grants.is_empty()), (20, false));
    assert!(grants.get(&host("s7.example")).is_some());
    assert!(grants.get(&host("s20.example")).is_none());
    assert!(!grants.waits());
    assert_eq!(some(21), Err(InvalidValue::TooMany { max: 20 }));

    let one = ServiceGrant::of(host("a.example")).unwrap();
    let waits = ServiceGrant::new(host("a.example:443"), false, true, true).unwrap();
    assert_eq!(
        ServiceGrants::new(vec![one, waits.clone()]),
        Err((1, InvalidValue::Duplicate))
    );
    assert!(ServiceGrants::new(vec![waits]).unwrap().waits());
    assert!(ServiceGrants::default().is_empty());
}

#[test]
fn a_new_version_is_compared_with_the_one_before() {
    let service = |waits: bool| {
        let written = WrittenService {
            waits,
            ..WrittenService::default()
        };
        Service::read(&written).unwrap()
    };
    let services = |all: &[(&str, bool)]| {
        let all = all
            .iter()
            .map(|(name, waits)| (host(name), service(*waits)));
        Services::new(all.collect()).unwrap()
    };
    let before = services(&[
        ("b.example", false),
        ("c.example", false),
        ("d.example", true),
    ]);
    let now = services(&[
        ("a.example", false),
        ("b.example", true),
        ("d.example", true),
    ]);
    let changes = now.changes(&before);
    let changes: Vec<_> = changes
        .iter()
        .map(|(host, change)| (host.as_str(), change.as_str()))
        .collect();
    let expected = [
        ("a.example", "added"),
        ("b.example", "changed"),
        ("c.example", "removed"),
    ];
    assert_eq!(changes, expected);
    assert_eq!(now.changes(&now), []);
}

#[test]
fn the_grant_that_a_service_needs_permits_no_more_than_it_must() {
    let service = Service::read(&WrittenService {
        waits: true,
        ..WrittenService::default()
    });
    let service = service.unwrap();
    let wanted = |name: &str, granted: Option<&ServiceGrant>| {
        ServiceGrant::wanted(&host(name), &service, granted)
    };
    let expected = ServiceGrant::new(host("a.example"), false, true, true).unwrap();
    assert_eq!(wanted("a.example", None), expected);
    let expected = ServiceGrant::new(host("mailer:8025"), true, true, true).unwrap();
    assert_eq!(wanted("mailer:8025", None), expected);
    // What the site decided stays, but for the waiting.
    let granted = ServiceGrant::new(host("a.example"), true, false, false).unwrap();
    let expected = ServiceGrant::new(host("a.example"), true, false, true).unwrap();
    assert_eq!(wanted("a.example", Some(&granted)), expected);
}
