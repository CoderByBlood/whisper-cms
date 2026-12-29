//! Contract tests of the address of a proxy, its user, and what is reached without it
//! (specs/028-outbound-network contracts/configuration.md, *Instance settings*).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use domain::configuration::{DirectHosts, InvalidValue, OutboundSettings, ProxyAddress, ProxyUser};
use domain::secrets::SecretValue;

fn told(secret: &SecretValue) -> String {
    String::from_utf8(secret.expose().to_vec()).unwrap()
}

#[test]
fn an_address_has_its_scheme_its_host_and_its_port() {
    for (text, scheme, host) in [
        ("http://proxy.lan:3128", "http", "proxy.lan:3128"),
        ("HTTPS://Proxy.lan:443", "https", "proxy.lan:443"),
        ("http://my_proxy-1:1", "http", "my_proxy-1:1"),
        ("http://10.0.0.1:65535", "http", "10.0.0.1:65535"),
        ("http://[2001:db8::1]:80", "http", "[2001:db8::1]:80"),
    ] {
        let address = ProxyAddress::parse(text).unwrap();
        assert_eq!((address.scheme(), address.host()), (scheme, host), "{text}");
        assert_eq!(address.to_string(), format!("{scheme}://{host}"));
        assert_eq!(told(&address.whole()), address.to_string());
    }
}

#[test]
fn what_is_no_address_of_a_proxy_is_refused() {
    for text in [
        "",
        "proxy.lan:80",
        "socks5://proxy.lan:80",
        "http://proxy.lan",
        "http://proxy.lan:",
        "http://proxy.lan:0",
        "http://proxy.lan:+80",
        "http://proxy.lan:65536",
        "http://proxy.lan:80/",
        "http://:80",
        "http://pro xy:80",
        "http://pröxy:80",
        "http://2001:db8::1:80",
        "http://[proxy.lan]:80",
        "http://[2001:db8::1:80",
        "http://[2001:db8::1]:0",
        "http://[2001:db8::1]",
    ] {
        let refused = ProxyAddress::parse(text);
        assert!(
            matches!(refused, Err(InvalidValue::Malformed { .. })),
            "{text}"
        );
    }
    assert_eq!(
        ProxyAddress::parse("http://ana@proxy.lan:80"),
        Err(InvalidValue::Credentials)
    );
}

#[test]
fn a_user_and_a_password_are_written_so_that_nothing_ends_them() {
    let address = ProxyAddress::parse("https://proxy.lan:3128").unwrap();
    let user = ProxyUser::new("Ana-1@x").unwrap();
    let password = SecretValue::new("p:/é9".into()).unwrap();
    let whole = address.with_user(&user, &password).unwrap();
    assert_eq!(
        told(&whole),
        "https://Ana%2D1%40x:p%3A%2F%C3%A99@proxy.lan:3128"
    );
    let no_text = SecretValue::new(vec![0xff, 0xfe]).unwrap();
    assert!(address.with_user(&user, &no_text).is_none());
}

#[test]
fn a_variable_may_leave_out_the_scheme_and_the_port_and_have_a_user() {
    for (value, address, whole) in [
        ("proxy.lan", "http://proxy.lan:80", "http://proxy.lan:80"),
        (
            "http://proxy.lan:3128/a?b#c",
            "http://proxy.lan:3128",
            "http://proxy.lan:3128",
        ),
        (
            "HTTPS://proxy.lan",
            "https://proxy.lan:443",
            "https://proxy.lan:443",
        ),
        (
            "http://ana:p%40-._~!$&'()*+,;=1@proxy.lan:3128",
            "http://proxy.lan:3128",
            "http://ana:p%40-._~!$&'()*+,;=1@proxy.lan:3128",
        ),
    ] {
        let (read, secret) = ProxyAddress::of_variable(value).unwrap();
        assert_eq!(read.to_string(), address, "{value}");
        assert_eq!(told(&secret), whole, "{value}");
    }
    for value in ["", "socks5://proxy.lan:80", "http://a b@proxy.lan:80"] {
        assert!(ProxyAddress::of_variable(value).is_none(), "{value}");
    }
}

#[test]
fn a_user_has_a_name_that_no_log_shows() {
    let longest = "a".repeat(128);
    for name in ["a", "ana@example.com", &longest] {
        let user = ProxyUser::new(name).unwrap();
        assert_eq!(user.as_str(), name);
        assert_eq!(format!("{user:?}"), "ProxyUser");
    }
    for name in ["", "a:b", "a b", "é", &format!("{longest}a")] {
        assert!(ProxyUser::new(name).is_err(), "{name}");
    }
}

#[test]
fn hosts_and_networks_are_reached_directly() {
    for (text, read) in [("Example.LAN", "example.lan"), ("10.0.0.0/8", "10.0.0.0/8")] {
        assert_eq!(DirectHosts::read(text).as_deref(), Ok(read));
    }
    for text in ["", "*", "http://example.lan", "example.lan:80"] {
        assert!(DirectHosts::read(text).is_err(), "{text}");
    }
    let two = ["example.lan", "10.0.0.0/8"];
    let hosts = DirectHosts::new(two.map(str::to_owned).to_vec()).unwrap();
    assert_eq!(hosts.iter().collect::<Vec<_>>(), two);
    let many = |count| DirectHosts::new(vec!["example.lan".to_owned(); count]);
    assert!(many(100).is_ok());
    assert_eq!(many(101), Err(InvalidValue::TooMany { max: 100 }));
}

#[test]
fn settings_show_only_which_way_it_is() {
    let through = OutboundSettings::Proxy {
        address: ProxyAddress::parse("http://proxy.lan:3128").unwrap(),
        user: None,
        direct: DirectHosts::default(),
    };
    for (settings, shown) in [
        (OutboundSettings::default(), "Variables"),
        (OutboundSettings::Direct, "Direct"),
        (through, "Proxy"),
    ] {
        assert_eq!(format!("{settings:?}"), shown);
    }
}
