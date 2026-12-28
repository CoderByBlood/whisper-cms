//! Contract tests of whose endpoint an address is (specs/027-plugin-endpoints data-model.md
//! `EndpointTable` and `address::servers_own`; research R3, R4).

use std::collections::BTreeMap;

use domain::address::{HEALTH_ADDRESS, NOTICE_ADDRESS, OfPlugin, ServersOwn, servers_own};
use domain::endpoint::{
    Endpoint, EndpointName, EndpointTable, Endpoints, Found, Lookup, WrittenEndpoint, WrittenProof,
};
use domain::policy::ExtensionId;
use proptest::prelude::*;

/// Endpoints with these methods and paths, called `e0`, `e1`, and so on.
fn endpoints(all: &[(&str, &str)]) -> Option<Endpoints> {
    let read = |(at, (method, path)): (usize, &(&str, &str))| {
        let written = WrittenEndpoint {
            method: Some(method),
            path: Some(path),
            ..WrittenEndpoint::default()
        };
        let name = EndpointName::new(&format!("e{at}")).ok()?;
        Some((name, Endpoint::read(&written).ok()?))
    };
    let all: Option<BTreeMap<_, _>> = all.iter().enumerate().map(read).collect();
    Endpoints::new(all?).ok()
}

fn table(plugins: &[(&str, &[(&str, &str)])]) -> Option<EndpointTable> {
    let plugins = plugins
        .iter()
        .map(|(id, all)| Some((ExtensionId::parse(id).ok()?, endpoints(all)?)));
    plugins.collect::<Option<Vec<_>>>().map(EndpointTable::new)
}

fn found(table: &EndpointTable, path: &str, method: &str) -> Option<(String, usize, Vec<String>)> {
    match table.find(path, method) {
        Lookup::Found(Found {
            plugin,
            number,
            segments,
            ..
        }) => Some((plugin.to_string(), number, segments.into_values().collect())),
        Lookup::OtherMethods(_) | Lookup::Nothing => None,
    }
}

#[test]
fn the_servers_own_addresses_are_told_from_all_others() {
    assert_eq!(servers_own(HEALTH_ADDRESS), Some(ServersOwn::Health));
    assert_eq!(servers_own(NOTICE_ADDRESS), Some(ServersOwn::Notice));
    for path in [
        "",
        "/",
        "about",
        "/about/",
        "/_other/",
        "/%zz",
        "/a/_whisper/health",
        "//_whisper",
    ] {
        assert_eq!(servers_own(path), None, "{path}");
    }
    for path in [
        "/_whisper",
        "/_whisper/",
        "/_whisper/health/",
        "/_Whisper/health",
        "/_whisper/repository",
        "/_whisper/repository/notice/",
        "/_whisper/Repository/notice",
        "/_whisper/plugins/acme",
        "/_whisper/plugins/acme/shop",
        "/_whisper/plugins/acme/shop/",
        "/_whisper/plugin/acme/shop/a",
        "/_whisper/plugins//shop/a",
        "/_whisper/plugins/acme/shop//a",
        "/_whisper/plugins/a b/shop/a",
        "/_whisper/plugins/acme/shop/../a",
        "/_whisper/plugins/acme/shop/%2e%2e/a",
        "/_whisper/plugins/acme/shop/a%2Fb",
        "/_whisper/plugins/acme/shop/%zz",
        "/_whisper/plugins/acme%2Fshop/a/b",
    ] {
        assert_eq!(servers_own(path), Some(ServersOwn::Nothing), "{path}");
    }
    for path in [
        "/_whisper/plugins/acme/shop.eu/Paid/1",
        "/_whisper/plugins/acme/shop.eu/Paid/1/",
        "/%5Fwhisper/Plugins/ACME/shop%2Eeu/P%61id/1",
    ] {
        let own = OfPlugin {
            plugin: ExtensionId::parse("acme/shop.eu").unwrap(),
            rest: vec!["Paid".to_owned(), "1".to_owned()],
        };
        assert_eq!(servers_own(path), Some(ServersOwn::Plugin(own)), "{path}");
    }
}

#[test]
fn a_request_finds_its_endpoint_or_the_methods_there_are() {
    let table = table(&[
        (
            "acme/shop",
            &[
                ("POST", "orders/{number}/paid"),
                ("GET", "orders/{number}/paid"),
                ("GET", "events.ics"),
            ],
        ),
        ("acme.a/b", &[("POST", "x")]),
        ("acme/a.b", &[("POST", "x")]),
        ("acme/none", &[]),
    ])
    .unwrap();
    let paid = "/_whisper/plugins/acme/shop/orders/N%C2%B0%2017/PAID/";
    let number = vec!["N° 17".to_owned()];
    assert_eq!(
        found(&table, paid, "POST"),
        Some(("acme/shop".to_owned(), 0, number.clone()))
    );
    for method in ["GET", "HEAD"] {
        assert_eq!(
            found(&table, paid, method),
            Some(("acme/shop".to_owned(), 1, number.clone()))
        );
    }
    assert_eq!(
        table.find(paid, "PUT"),
        Lookup::OtherMethods(vec!["GET", "HEAD", "POST"])
    );
    let calendar = "/_whisper/plugins/acme/shop/events.ics";
    assert_eq!(
        table.find(calendar, "POST"),
        Lookup::OtherMethods(vec!["GET", "HEAD"])
    );
    assert_eq!(
        found(&table, "/_whisper/plugins/acme.a/b/x", "POST")
            .unwrap()
            .0,
        "acme.a/b"
    );
    assert_eq!(
        found(&table, "/_whisper/plugins/acme/a.b/x", "POST")
            .unwrap()
            .0,
        "acme/a.b"
    );
    for path in [
        "/",
        HEALTH_ADDRESS,
        "/_whisper/plugins/acme/shop/other",
        "/_whisper/plugins/acme/none/x",
        "/_whisper/plugins/other/shop/events.ics",
        "/_whisper/plugins/acme/shop/events.ics/more",
    ] {
        assert_eq!(table.find(path, "GET"), Lookup::Nothing, "{path}");
    }
    let ids: Vec<_> = table.plugins().keys().map(ToString::to_string).collect();
    assert_eq!(ids, ["acme/a.b", "acme/shop", "acme.a/b"]);
    let (plugin, all) = table.plugins().iter().nth(1).unwrap();
    let address = all
        .all()
        .values()
        .next()
        .map(|one| EndpointTable::address(plugin, one));
    assert_eq!(
        address.as_deref(),
        Some("/_whisper/plugins/acme/shop/orders/{number}/paid")
    );
}

#[test]
fn the_text_says_everything_that_decides_answers_and_nothing_without_endpoints() {
    assert_eq!(EndpointTable::default().text(), "");
    assert!(EndpointTable::default().is_empty());
    assert_eq!(table(&[("acme/none", &[])]), Some(EndpointTable::default()));
    let written = WrittenEndpoint {
        method: Some("POST"),
        path: Some("paid"),
        headers: vec!["webhook-id", "content-type"],
        proof: Some(WrittenProof {
            signature: Some("slack"),
            secret: Some("s"),
            token: None,
        }),
        ..WrittenEndpoint::default()
    };
    let paid = (
        EndpointName::new("paid").unwrap(),
        Endpoint::read(&written).unwrap(),
    );
    let endpoints = Endpoints::new(BTreeMap::from([paid])).unwrap();
    let table = EndpointTable::new([(ExtensionId::parse("acme/shop").unwrap(), endpoints)]);
    assert!(!table.is_empty());
    assert_eq!(
        table.text(),
        "acme/shop paid POST paid 65536 content-type,webhook-id { signature = \"slack\", secret = \"s\" }\n"
    );
}

fn plugins() -> impl Strategy<Value = Vec<(String, Vec<(&'static str, String)>)>> {
    let part = prop::sample::select(vec!["a", "b", "a.b", "a_b"]);
    let id = (part.clone(), part).prop_map(|(publisher, name)| format!("{publisher}/{name}"));
    let path =
        prop::collection::vec(prop::sample::select(vec!["x", "Y", "{}"]), 1..4).prop_map(|parts| {
            let parts = parts.iter().enumerate().map(|(at, part)| match *part {
                "{}" => format!("{{n{at}}}"),
                literal => literal.to_owned(),
            });
            parts.collect::<Vec<_>>().join("/")
        });
    let endpoint = (prop::sample::select(vec!["GET", "POST"]), path);
    prop::collection::btree_map(id, prop::collection::vec(endpoint, 0..4), 0..6)
        .prop_map(|all| all.into_iter().collect())
}

proptest! {
    #[test]
    fn an_address_has_one_owner_whatever_the_order_of_plugins(
        plugins in plugins(),
        asked in prop::collection::vec(prop::sample::select(vec!["a", "b", "a.b", "a_b", "x", "y"]), 3..6),
    ) {
        let read: Vec<_> = plugins
            .iter()
            .filter_map(|(id, all)| {
                let all: Vec<_> = all.iter().map(|(method, path)| (*method, path.as_str())).collect();
                Some((ExtensionId::parse(id).ok()?, endpoints(&all)?))
            })
            .collect();
        let table = EndpointTable::new(read.clone());
        let turned = EndpointTable::new(read.iter().rev().cloned());
        let path = format!("/_whisper/plugins/{}", asked.join("/"));
        let lookup = table.find(&path, "GET");
        prop_assert_eq!(&lookup, &turned.find(&path, "GET"));
        prop_assert_eq!(table.text(), turned.text());
        // Only the plugin whose full name is in the address can own it, by one endpoint.
        let mut owners = 0;
        for (id, own) in &read {
            let rest: Vec<String> = asked[2..].iter().map(|&part| part.to_owned()).collect();
            let named = id.to_string() == asked[..2].join("/");
            let matching = own.all().values().filter(|one| {
                named && one.method().as_str() == "GET" && one.path().matches(&rest).is_some()
            });
            owners += matching.count();
        }
        prop_assert!(owners <= 1);
        prop_assert_eq!(matches!(lookup, Lookup::Found(_)), owners == 1);
    }
}
