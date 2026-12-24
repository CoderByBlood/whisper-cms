//! The proxy that a server reaches others through: the `[outbound]` settings, and the usual variables
//! (specs/028-outbound-network contracts/configuration.md, *Instance settings*; FR-034).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::ffi::OsString;

use application::configuration::{
    Key, Node, OutboundProxy, Overrides, Position, Problem, ProblemCode, ProxyOrigin, ProxyWarning,
    Value, outbound_proxy, validate_settings,
};
use application::secrets::SecretsError;
use domain::configuration::{DirectHosts, OutboundSettings, ProxyAddress, ProxyUser};
use domain::secrets::SecretValue;

use crate::support::{abs, entry, file, settings, table, text};

/// The `[outbound]` settings with `entries`, or what is wrong with them.
fn read(entries: Vec<(Key, Node)>) -> Result<OutboundSettings, Vec<Problem>> {
    let entries = vec![
        entry(1, "schema", Value::Integer(1)),
        entry(2, "site_directory", text(abs("/site"))),
        entry(3, "outbound", table(entries)),
    ];
    let read = validate_settings(Some(&file(settings(), entries)), &Overrides::default());
    read.map(|settings| settings.outbound().clone())
        .map_err(|invalid| {
            let all = invalid.files.iter().flat_map(|(_, found)| found.iter());
            all.cloned().collect()
        })
}

fn list(line: u32, name: &str, values: Vec<Value>) -> (Key, Node) {
    let nodes = values.into_iter().map(|value| Node {
        position: Position::new(line, 1),
        value,
    });
    entry(line, name, Value::Array(nodes.collect()))
}

fn password() -> SecretValue {
    SecretValue::new("p@ss:wörd".as_bytes().to_vec()).unwrap()
}

/// The proxy of `settings`, with `variables`.
fn proxy(
    settings: &OutboundSettings,
    variables: &[(&str, &str)],
) -> (Option<OutboundProxy>, Option<ProxyWarning>) {
    let variable = |name: &str| {
        let mut all = variables.iter();
        all.find(|(one, _)| *one == name)
            .map(|(_, value)| OsString::from(value))
    };
    outbound_proxy(settings, variable, |name| {
        assert_eq!(name.as_str(), "outbound.proxy.password");
        Ok(password())
    })
}

/// The whole address of `proxy`.
fn address(proxy: &OutboundProxy) -> Option<&str> {
    let address = proxy.address();
    address.map(|address| str::from_utf8(address.expose()).unwrap())
}

#[test]
fn the_settings_name_a_proxy_its_user_and_what_goes_around_it() {
    let settings = read(vec![
        entry(4, "proxy", text("HTTP://Proxy.example.lan:3128")),
        entry(5, "proxy_user", text("whisper")),
        list(6, "direct", vec![text("Example.lan"), text("10.0.0.0/8")]),
    ])
    .unwrap();
    let others = [("HTTPS_PROXY", "http://other:1"), ("NO_PROXY", "other")];
    let (proxy_, warning) = proxy(&settings, &others);
    let found = proxy_.unwrap();
    assert_eq!(warning, None);
    assert_eq!(found.origin(), ProxyOrigin::Setting);
    assert_eq!(found.host(), Some("proxy.example.lan:3128"));
    assert_eq!(found.direct(), "example.lan,10.0.0.0/8");
    assert_eq!(
        address(&found),
        Some("http://whisper:p%40ss%3Aw%C3%B6rd@proxy.example.lan:3128")
    );
    let shown = format!("{settings:?}{found:?}");
    assert!(shown.contains("Proxy"), "{shown}");
    assert!(
        !shown.contains("p%40ss") && !shown.contains("whisper"),
        "{shown}"
    );

    // Without a user, nobody asks for a password.
    let settings = read(vec![entry(4, "proxy", text("https://[2001:db8::1]:443"))]).unwrap();
    let asked = RefCell::new(false);
    let (found, warning) = outbound_proxy(
        &settings,
        |_| None,
        |_| {
            *asked.borrow_mut() = true;
            Ok(password())
        },
    );
    assert_eq!(
        (address(&found.unwrap()), warning),
        (Some("https://[2001:db8::1]:443"), None)
    );
    assert!(!*asked.borrow());
}

#[test]
fn a_password_that_cannot_be_sent_leaves_a_proxy_that_nothing_goes_around() {
    let settings = read(vec![
        entry(4, "proxy", text("http://proxy.example.lan:3128")),
        entry(5, "proxy_user", text("whisper")),
    ])
    .unwrap();
    let with = |secret: Result<Vec<u8>, SecretsError>| {
        let secret = secret.map(|secret| SecretValue::new(secret).unwrap());
        let (proxy, warning) = outbound_proxy(&settings, |_| None, |_| secret);
        let proxy = proxy.unwrap();
        assert_eq!(address(&proxy), None);
        assert_eq!(proxy.host(), Some("proxy.example.lan:3128"));
        warning.unwrap()
    };
    let error = SecretsError::WrongKey;
    assert_eq!(with(Err(error.clone())), ProxyWarning::Password(error));
    assert_eq!(with(Ok(vec![0xff])), ProxyWarning::Unfit);
    assert_eq!(with(Ok(vec![b'%'; 64 << 10])), ProxyWarning::Unfit);
}

#[test]
fn the_usual_variables_count_when_the_settings_name_none() {
    let unset = read(vec![]).unwrap();
    assert_eq!(unset, OutboundSettings::default());
    assert!(proxy(&unset, &[("HTTP_PROXY", "http://a:1")]).0.is_none());
    let none = read(vec![entry(4, "proxy", text("none"))]).unwrap();
    let (found, warning) = proxy(&none, &[("HTTPS_PROXY", "http://a:1")]);
    assert!(found.is_none() && warning.is_none());

    let all = [
        ("all_proxy", "http://d:1"),
        ("ALL_PROXY", "http://c:1"),
        ("https_proxy", "http://b:1"),
        ("HTTPS_PROXY", "http://a:1"),
    ];
    for (left, name, host) in [
        (4, "HTTPS_PROXY", "a:1"),
        (3, "https_proxy", "b:1"),
        (2, "ALL_PROXY", "c:1"),
        (1, "all_proxy", "d:1"),
    ] {
        let (found, warning) = proxy(&unset, &all[..left]);
        let found = found.unwrap();
        assert_eq!(found.origin(), ProxyOrigin::Variable(name));
        assert_eq!((found.host(), warning), (Some(host), None));
    }
    // An empty one is as none, but hides the same in lower case, as for other programs.
    let empty = [("HTTPS_PROXY", ""), ("https_proxy", "http://b:1")];
    assert!(proxy(&unset, &empty).0.is_none());
    let empty = [
        ("HTTPS_PROXY", ""),
        ("ALL_PROXY", "http://c:1"),
        ("no_proxy", " a, .b "),
    ];
    let found = proxy(&unset, &empty).0.unwrap();
    assert_eq!((found.host(), found.direct()), (Some("c:1"), " a, .b "));
}

#[test]
fn a_variable_is_read_as_other_programs_do() {
    let unset = OutboundSettings::Variables;
    for (value, whole, host) in [
        ("proxy.lan", "http://proxy.lan:80", "proxy.lan:80"),
        (
            "https://proxy.lan/",
            "https://proxy.lan:443",
            "proxy.lan:443",
        ),
        ("proxy_1:3128", "http://proxy_1:3128", "proxy_1:3128"),
        (
            "http://me:p%40ss@[::1]:3128/x",
            "http://me:p%40ss@[::1]:3128",
            "[::1]:3128",
        ),
    ] {
        let (found, warning) = proxy(&unset, &[("HTTPS_PROXY", value)]);
        let found = found.unwrap();
        assert_eq!((address(&found), found.host()), (Some(whole), Some(host)));
        assert_eq!(warning, None, "{value}");
    }
    for value in [
        "socks5://me:hunter2@proxy.lan:1080",
        "http://",
        "http://me:hunter 2@proxy.lan:80",
        "http://proxy.lan:0",
        "http://[proxy]:1",
        "http://proxy.lan:99999",
    ] {
        let (found, warning) = proxy(&unset, &[("ALL_PROXY", value), ("NO_PROXY", "a.lan")]);
        let found = found.unwrap();
        assert_eq!((address(&found), found.host()), (None, None), "{value}");
        assert_eq!(found.direct(), "a.lan");
        let warning = warning.unwrap();
        assert_eq!(warning, ProxyWarning::Variable("ALL_PROXY"));
        assert!(!format!("{warning}{warning:?}{found:?}").contains("hunter"));
    }
}

#[test]
fn every_mistake_is_told_at_its_place_without_its_value() {
    let wrong = |entries| {
        let found = read(entries).unwrap_err();
        let shown = found.iter().map(|problem| {
            assert!(!format!("{problem:?}").contains("hunter2"), "{problem:?}");
            (
                problem.setting.clone().unwrap(),
                problem.code,
                problem.position.unwrap().line,
            )
        });
        shown.collect::<Vec<_>>()
    };
    let (proxy, user, direct) = ("outbound.proxy", "outbound.proxy_user", "outbound.direct");
    let invalid = ProblemCode::InvalidValue;
    let found = wrong(vec![entry(
        4,
        "proxy",
        text("http://me:hunter2@proxy.lan:3128"),
    )]);
    let credential = ProblemCode::CredentialInAddress;
    assert_eq!(found, [(proxy.to_owned(), credential, 4)]);
    for refused in [
        "proxy.lan:3128",
        "http://proxy.lan",
        "http://proxy.lan:3128/",
        "socks5://proxy.lan:1080",
        "http://:3128",
        "http://proxy.lan:",
        "",
    ] {
        let found = wrong(vec![entry(4, "proxy", text(refused))]);
        assert_eq!(found, [(proxy.to_owned(), invalid, 4)], "{refused}");
    }
    let good = || entry(4, "proxy", text("http://proxy.lan:3128"));
    for refused in ["", "a:hunter2", "a b", "ä", &"a".repeat(129)] {
        let found = wrong(vec![good(), entry(5, "proxy_user", text(refused))]);
        assert_eq!(found, [(user.to_owned(), invalid, 5)], "{refused}");
    }
    for refused in ["*", "https://a.lan", "a.lan:80", "10.0.0.1/8", ""] {
        let found = wrong(vec![good(), list(5, "direct", vec![text(refused)])]);
        assert_eq!(found, [(direct.to_owned(), invalid, 5)], "{refused}");
    }
    let found = wrong(vec![good(), list(5, "direct", vec![text("a.lan"); 101])]);
    assert_eq!(found, [(direct.to_owned(), invalid, 5)]);

    let kind = ProblemCode::WrongType;
    let found = wrong(vec![
        entry(4, "proxy", Value::Integer(1)),
        entry(5, "proxy_user", Value::Integer(1)),
        entry(6, "direct", text("a.lan")),
    ]);
    let all = [(proxy, 4), (user, 5), (direct, 6)];
    let all = all.map(|(name, line)| (name.to_owned(), kind, line));
    assert_eq!(found, all);

    // Nothing says something of a proxy that is not there.
    let alone = || {
        vec![
            entry(5, "proxy_user", text("whisper")),
            list(6, "direct", vec![text("a.lan")]),
        ]
    };
    let expected = [
        (user.to_owned(), invalid, 5),
        (direct.to_owned(), invalid, 6),
    ];
    assert_eq!(wrong(alone()), expected);
    let none = [vec![entry(4, "proxy", text("none"))], alone()].concat();
    assert_eq!(wrong(none), expected);
}

/// Neither a user nor what surrounds one gets into a log.
#[test]
fn the_debug_text_of_the_settings_names_nobody() {
    let proxied = |user: &str| OutboundSettings::Proxy {
        address: ProxyAddress::parse("http://proxy.example:3128").unwrap(),
        user: Some(ProxyUser::new(user).unwrap()),
        direct: DirectHosts::default(),
    };
    let all = [
        OutboundSettings::Variables,
        OutboundSettings::Direct,
        proxied("whisper"),
    ];
    assert_eq!(format!("{all:?}"), "[Variables, Direct, Proxy]");
    let user = ProxyUser::new("whisper").unwrap();
    assert_eq!(format!("{user:?}"), "ProxyUser");
}
