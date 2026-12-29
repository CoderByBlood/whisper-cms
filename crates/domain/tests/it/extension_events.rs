//! Contract tests of events, their data, the phases, and the budget of a request
//! (specs/022-event-bus-phases/data-model.md, research R1, R5, R6, R8).

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use domain::configuration::InvalidValue;
use domain::content::{ContentKind, TypeSlug};
use domain::extension::{
    Capability, Event, EventLimits, EventName, HostCall, HostInterface, InvocationLimits, Phase,
    PluginOrder, REQUEST_HEADERS, RESPONSE_HEADERS, RequestBudget, Subscriber, Subscriptions,
};
use domain::feed::FeedFormat;
use domain::plugin_event::{EventShape, PluginEventName, PluginSubscription, ValueName, ValueUse};
use domain::policy::ExtensionId;
use domain::repository::CommitId;
use proptest::prelude::*;
use serde_json::{Value, json};

/// The data of `event`, read as any extension reads it.
fn read(event: &Event) -> Value {
    serde_json::from_str(event.data()).unwrap_or(Value::Null)
}

fn commit() -> Option<CommitId> {
    CommitId::parse(&"ab".repeat(20)).ok()
}

/// Headers that no event may ever pass.
const FORBIDDEN: [&str; 7] = [
    "cookie",
    "authorization",
    "proxy-authorization",
    "forwarded",
    "x-forwarded-for",
    "x-real-ip",
    "set-cookie",
];

#[test]
fn every_event_has_its_name_number_and_family() {
    let numbers: Vec<_> = EventName::ALL.iter().map(|one| one.number()).collect();
    assert_eq!(numbers, [1, 2, 3, 4, 5, 6, 8, 9, 10]);
    for one in EventName::ALL {
        assert_eq!(EventName::named(one.as_str()), Some(*one));
        assert_eq!(one.to_string(), one.as_str());
        assert_eq!(
            one.as_str(),
            format!(
                "{}.{}",
                one.family(),
                one.as_str().split('.').nth(1).unwrap_or_default()
            )
        );
        assert!(one.shows().starts_with(char::is_lowercase));
        let observes = one.needs() == Some(Capability::ObserveRequests);
        assert_eq!(one.of_a_request(), observes);
    }
    let families: Vec<_> = EventName::ALL.iter().map(|one| one.family()).collect();
    assert_eq!(
        families,
        [
            "request", "content", "response", "response", "system", "system", "sitemap", "sitemap",
            "content"
        ]
    );
    for none in ["", "request", "Request.Received", "init", "system.started "] {
        assert_eq!(EventName::named(none), None, "{none}");
    }
}

#[test]
fn each_event_is_handled_in_its_phase() {
    let phases: Vec<_> = EventName::ALL.iter().map(|one| one.phase()).collect();
    assert_eq!(
        phases,
        [
            Phase::Propose,
            Phase::Propose,
            Phase::Propose,
            Phase::Finalize,
            Phase::System,
            Phase::System,
            Phase::Sitemap,
            Phase::Sitemap,
            Phase::System
        ]
    );
}

#[test]
fn request_time_events_need_observe_requests_and_system_events_nothing() {
    let needs: Vec<_> = EventName::ALL.iter().map(|one| one.needs()).collect();
    let observe = Some(Capability::ObserveRequests);
    let guide = Some(Capability::GuideCrawlers);
    let follow = Some(Capability::FollowContent);
    assert_eq!(
        needs,
        [
            observe, observe, observe, observe, None, None, guide, guide, follow
        ]
    );
}

#[test]
fn a_request_passes_only_the_listed_headers_in_their_order() {
    let headers: Vec<(&str, &[u8])> = vec![
        ("User-Agent", b"Browser/1.0"),
        ("Cookie", b"session=secret"),
        ("Authorization", b"Bearer secret"),
        ("X-Forwarded-For", b"203.0.113.9"),
        ("accept", b"text/html"),
        ("Accept", b"second"),
        ("X-Custom", b"anything"),
    ];
    let event = Event::request("GET", "/blog/", Some("page=2"), None, &headers);
    assert_eq!(event.name(), EventName::RequestReceived);
    assert_eq!(
        event.data(),
        r#"{"method":"GET","path":"/blog/","query":"page=2","feed":null,"headers":{"accept":"text/html","user-agent":"Browser/1.0"},"cut":[]}"#
    );
    assert_eq!(event.cut(), [] as [String; 0]);
    let none = Event::request("HEAD", "/", None, None, &[]);
    assert_eq!(
        read(&none),
        json!({"method": "HEAD", "path": "/", "query": null, "feed": null, "headers": {}, "cut": []})
    );
}

#[test]
fn events_say_for_which_feed_a_request_is() {
    for format in FeedFormat::ALL {
        let feed = Some(format);
        for event in [
            Event::request("GET", "/feed/", None, feed, &[]),
            Event::answering(200, feed, &[]),
            Event::sent(200, feed, 1, true, 1),
        ] {
            assert_eq!(read(&event)["feed"], format.as_str());
        }
    }
}

#[test]
fn every_listed_header_is_passed_and_no_other() {
    let names: Vec<String> = REQUEST_HEADERS
        .iter()
        .chain(&FORBIDDEN)
        .map(|name| name.to_ascii_uppercase())
        .collect();
    let headers: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &b"v"[..]))
        .collect();
    let data = read(&Event::request("GET", "/", None, None, &headers));
    let passed: Vec<String> = data["headers"]
        .as_object()
        .map_or_default(|headers| headers.keys().cloned().collect());
    assert_eq!(passed, REQUEST_HEADERS);
}

#[test]
fn text_is_escaped_as_json() {
    let event = Event::request(
        "GET",
        "/\"quoted\"\\back\nline\rreturn\ttab\u{1}é",
        None,
        None,
        &[],
    );
    let data = read(&event);
    assert_eq!(data["path"], "/\"quoted\"\\back\nline\rreturn\ttab\u{1}é");
    assert!(
        event
            .data()
            .contains(r#"\"quoted\"\\back\nline\rreturn\ttab\u0001é"#)
    );
}

#[test]
fn what_json_can_hold_is_written_as_it_is() {
    let event = Event::request("GET", "/a b\u{1f}", None, None, &[]);
    assert!(event.data().contains(r#""path":"/a b\u001f""#));
}

#[test]
fn a_value_may_be_as_long_as_the_limit_says() {
    // With its quotes.
    let path = "a".repeat(EventLimits::VALUE - 2);
    let cut = |path: &str| Event::request("GET", path, None, None, &[]).cut().len();
    assert_eq!((cut(&path), cut(&format!("{path}a"))), (0, 1));
}

#[test]
fn every_event_says_what_it_shows() {
    let shown: BTreeSet<_> = EventName::ALL.iter().map(|one| one.shows()).collect();
    assert_eq!(shown.len(), EventName::ALL.len());
}

#[test]
fn a_header_with_bytes_that_are_not_visible_is_changed_and_named() {
    let headers: Vec<(&str, &[u8])> = vec![("user-agent", b"a\xffb\x00c d\te")];
    let event = Event::request("GET", "/", None, None, &headers);
    assert_eq!(
        read(&event)["headers"]["user-agent"],
        "a\u{fffd}b\u{fffd}c d\te"
    );
    assert_eq!(event.cut(), ["headers.user-agent"]);
    assert_eq!(read(&event)["cut"], json!(["headers.user-agent"]));
}

#[test]
fn a_long_value_is_cut_at_a_character_and_named() {
    let path = format!("/{}", "é".repeat(5_000));
    let event = Event::request("GET", &path, None, None, &[]);
    let data = read(&event);
    let kept = data["path"].as_str().unwrap_or_default();
    assert!(path.starts_with(kept));
    assert!(kept.len() + 2 <= EventLimits::VALUE);
    assert!(kept.len() + 4 > EventLimits::VALUE, "{}", kept.len());
    assert_eq!(event.cut(), ["path"]);
}

#[test]
fn all_values_together_stay_within_the_limit_of_an_event() {
    let long = vec![b'x'; 10_000];
    let headers: Vec<(&str, &[u8])> = REQUEST_HEADERS
        .iter()
        .map(|name| (*name, long.as_slice()))
        .collect();
    let text = "y".repeat(10_000);
    let event = Event::request(&text, &text, Some(&text), None, &headers);
    assert!(
        event.data().len() <= EventLimits::EVENT,
        "{}",
        event.data().len()
    );
    let data = read(&event);
    assert_eq!(
        data["cut"].as_array().map(Vec::len),
        Some(event.cut().len())
    );
    // Every value is named, as each was cut, and the last ones are empty.
    assert_eq!(event.cut().len(), 3 + REQUEST_HEADERS.len());
    assert_eq!(data["headers"]["user-agent"], "");
}

#[test]
fn content_answering_sent_and_system_events_carry_their_data() {
    let post = Event::content(&ContentKind::Post, "/2026/hello/");
    assert_eq!(post.name(), EventName::ContentResolved);
    assert_eq!(
        read(&post),
        json!({"kind": "post", "address": "/2026/hello/", "cut": []})
    );
    assert_eq!(
        read(&Event::content(&ContentKind::Page, "/about/"))["kind"],
        "page"
    );
    let recipes = TypeSlug::new("recipes").map(ContentKind::Custom);
    if let Ok(kind) = recipes {
        assert_eq!(
            read(&Event::content(&kind, "/recipes/soup/"))["kind"],
            "recipes"
        );
    }

    let headers: Vec<(&str, &[u8])> = vec![
        ("Location", b"/new/"),
        ("Set-Cookie", b"a=b"),
        ("content-type", b"text/html"),
    ];
    let answering = Event::answering(301, None, &headers);
    assert_eq!(answering.name(), EventName::ResponseAnswering);
    assert_eq!(
        answering.data(),
        r#"{"status":301,"feed":null,"headers":{"content-type":"text/html","location":"/new/"},"cut":[]}"#
    );
    let every: Vec<(&str, &[u8])> = RESPONSE_HEADERS
        .iter()
        .map(|name| (*name, &b"v"[..]))
        .collect();
    let keys = read(&Event::answering(200, None, &every))["headers"]
        .as_object()
        .map_or_default(|headers| headers.keys().cloned().collect::<Vec<_>>());
    assert_eq!(keys, RESPONSE_HEADERS);

    let sent = Event::sent(200, None, 1_234, false, 7);
    assert_eq!(sent.name(), EventName::ResponseSent);
    assert_eq!(
        sent.data(),
        r#"{"status":200,"feed":null,"bytes":1234,"complete":false,"milliseconds":7,"cut":[]}"#
    );
    assert_eq!(read(&Event::sent(404, None, 0, true, 0))["complete"], true);

    if let Some(commit) = commit() {
        let started = Event::started(&commit);
        let stopping = Event::stopping(&commit);
        assert_eq!(started.name(), EventName::SystemStarted);
        assert_eq!(stopping.name(), EventName::SystemStopping);
        assert_eq!(read(&started), json!({"commit": "ab".repeat(20)}));
        assert_eq!(started.data(), stopping.data());
        assert_eq!(started.cut(), [] as [String; 0]);
    }
}

#[test]
fn each_phase_allows_its_calls() {
    let allowed: Vec<(&str, Vec<&str>)> = Phase::ALL
        .iter()
        .map(|phase| {
            let calls = HostCall::ALL
                .iter()
                .filter(|call| phase.allows(**call))
                .map(|call| call.as_str())
                .collect();
            (phase.as_str(), calls)
        })
        .collect();
    assert_eq!(allowed, documented());
}

/// The table of the phases (specs/022-event-bus-phases research R6), with those of later features.
fn documented() -> Vec<(&'static str, Vec<&'static str>)> {
    vec![
        ("start", vec!["log.write", "settings.read"]),
        ("observe", vec![]),
        (
            "propose",
            vec![
                "log.write",
                "settings.read",
                "events.read",
                "content.find",
                "content.read",
                "response.propose",
                "script.propose",
                "plugin-events.emit",
                "services.call",
            ],
        ),
        (
            "answer",
            vec![
                "log.write",
                "settings.read",
                "theme.request",
                "theme.found",
                "theme.asset",
                "theme.answer",
                "content.find",
                "content.read",
            ],
        ),
        (
            "endpoint",
            vec![
                "log.write",
                "settings.read",
                "content.find",
                "content.read",
                "plugin-events.emit",
                "endpoint.request",
                "endpoint.message",
                "endpoint.answer",
                "services.call",
                "services.outcome",
                "services.content",
                "services-wait.wait",
            ],
        ),
        (
            "outcome",
            vec![
                "log.write",
                "settings.read",
                "plugin-events.emit",
                "services.call",
                "services.outcome",
                "services.content",
            ],
        ),
        ("apply", vec![]),
        (
            "finalize",
            vec![
                "log.write",
                "settings.read",
                "events.read",
                "plugin-events.emit",
                "services.call",
            ],
        ),
        (
            "system",
            vec![
                "log.write",
                "settings.read",
                "events.read",
                "content.find",
                "content.read",
                "plugin-events.emit",
                "services.call",
            ],
        ),
        (
            "sitemap",
            vec![
                "log.write",
                "settings.read",
                "events.read",
                "content.find",
                "content.read",
                "sitemap.answer",
            ],
        ),
    ]
}

/// Principle VI.1: only what the handler of an endpoint waits for may delay a visitor.
#[test]
fn only_an_endpoint_may_wait_for_a_service() {
    let waits = |phase: &&Phase| phase.allows(HostCall::ServiceWait);
    let phases: Vec<_> = Phase::ALL.iter().filter(waits).collect();
    assert_eq!(phases, [&Phase::Endpoint]);
}

#[test]
fn every_host_function_is_a_call_that_the_phases_know() {
    let calls: BTreeSet<_> = HostInterface::FUNCTIONS
        .iter()
        .map(|one| one.call)
        .collect();
    assert_eq!(calls, HostCall::ALL.iter().copied().collect());
    for function in HostInterface::FUNCTIONS {
        assert_eq!(
            format!(
                "{}.{}",
                function.module.trim_start_matches("whispercms:"),
                function.name
            ),
            function.call.as_str()
        );
        // In the table of the phases (specs/022-event-bus-phases research R6).
        assert!(Phase::ALL.iter().any(|phase| phase.allows(function.call)));
    }
}

#[test]
fn handlers_share_the_budget_of_a_request_equally() {
    let limits = InvocationLimits::STANDARD;
    let budget = RequestBudget::STANDARD;
    let shares: Vec<_> = [0, 1, 2, 3, 20, 1_000]
        .into_iter()
        .map(|handlers| budget.share(handlers, &limits))
        .collect();
    assert_eq!(
        shares,
        [
            (20_000_000, Duration::from_millis(50)),
            (20_000_000, Duration::from_millis(50)),
            (20_000_000, Duration::from_millis(25)),
            (13_333_333, Duration::from_nanos(16_666_666)),
            (2_000_000, Duration::from_micros(2_500)),
            (40_000, Duration::from_micros(50)),
        ]
    );
    let huge = budget.share(usize::MAX, &limits);
    assert!(huge.0 < 10 && huge.1 < Duration::from_micros(1));
    let tight = InvocationLimits {
        time: Duration::from_millis(1),
        ..limits
    };
    assert_eq!(budget.share(1, &tight).1, Duration::from_millis(1));
}

/// specs/081-plugin-events research R6.
#[test]
fn what_an_emitter_left_is_divided_among_all_that_it_causes() {
    let limits = InvocationLimits::STANDARD;
    let (least_work, least_time) = RequestBudget::LEAST_PART;
    assert_eq!(
        (least_work, least_time),
        (100_000, Duration::from_micros(100))
    );
    let parts = |work, time, calls| RequestBudget::parts((work, time), calls, &limits);
    let ms = Duration::from_millis;
    assert_eq!(
        parts(20_000_000, ms(50), 20),
        Some((1_000_000, Duration::from_micros(2_500)))
    );
    // Never more than an invocation may take.
    let much = parts(90_000_000, ms(900), 1);
    assert_eq!(much, Some((limits.work, limits.time)));
    // At the least amount, and just below it in either.
    let calls = 200;
    let (work, time) = (least_work * 200, least_time * 200);
    assert_eq!(parts(work, time, calls), Some((least_work, least_time)));
    assert_eq!(parts(work - 1, time, calls), None);
    let shorter = time.saturating_sub(Duration::from_nanos(200));
    assert_eq!(parts(work, shorter, calls), None);
    assert_eq!(parts(0, Duration::ZERO, 1), None);
    assert_eq!(parts(work, time, usize::MAX), None);
    // Of no calls, there is nothing to divide.
    assert_eq!(parts(work, time, 0), None);
}

fn id(name: &str) -> Option<ExtensionId> {
    ExtensionId::parse(name).ok()
}

#[test]
fn subscriptions_keep_each_events_extensions_in_name_order() {
    let (Some(b), Some(a), Some(c)) = (id("acme/b"), id("acme/a"), id("other/c")) else {
        return;
    };
    let both = BTreeSet::from([EventName::RequestReceived, EventName::SystemStarted]);
    let request = BTreeSet::from([EventName::RequestReceived, EventName::ResponseAnswering]);
    let content = BTreeSet::from([EventName::ContentResolved]);
    let by_name = PluginOrder::default();
    let subscriptions = Subscriptions::new(
        &by_name,
        [(&b, &both), (&c, &content), (&a, &request), (&a, &request)],
    );
    assert_eq!(
        subscriptions.handlers(EventName::RequestReceived),
        [a.clone(), b.clone()]
    );
    assert_eq!(
        subscriptions.handlers(EventName::ContentResolved),
        std::slice::from_ref(&c)
    );
    assert_eq!(subscriptions.handlers(EventName::ResponseSent), []);
    assert_eq!(subscriptions.request_handlers(), 4);
    assert!(!subscriptions.none_for_requests() && !subscriptions.is_empty());
    assert_eq!(
        subscriptions.text(),
        "request.received acme/a acme/b\ncontent.resolved other/c\nresponse.answering acme/a\nsystem.started acme/b\n"
    );

    let system = BTreeSet::from([EventName::SystemStopping]);
    let quiet = Subscriptions::new(&by_name, [(&a, &system)]);
    assert!(quiet.none_for_requests() && !quiet.is_empty());
    assert_eq!(quiet.request_handlers(), 0);
    let sent = BTreeSet::from([EventName::ResponseSent]);
    assert!(!Subscriptions::new(&by_name, [(&a, &sent)]).none_for_requests());
    let empty = Subscriptions::default();
    assert!(empty.is_empty() && empty.none_for_requests());
    assert_eq!(empty.text(), "");
}

/// specs/081-plugin-events research R5, R7.
#[test]
fn a_plugin_event_has_its_subscribers_in_the_order_of_the_site() {
    let names = ["acme/a", "acme/b", "beta/c"].map(id);
    let [Some(a), Some(b), Some(c)] = &names else {
        return;
    };
    let event = |text: &str| PluginEventName::parse(text).expect("a name");
    let (viewed, paid) = (event("acme/shop:viewed"), event("acme/shop:paid"));
    let shape = |value: &str| {
        let of = ValueUse::parse("text").expect("a type");
        EventShape::new([(ValueName::new(value).expect("a name"), of)]).expect("one value")
    };
    let listens = |value: &str| PluginSubscription {
        shape: shape(value),
        ..PluginSubscription::default()
    };
    let of_a = BTreeMap::from([(viewed.clone(), listens("x"))]);
    let of_b = BTreeMap::from([(viewed.clone(), listens("y")), (paid.clone(), listens("z"))]);
    let of_c = BTreeMap::from([(viewed.clone(), listens("x"))]);
    let order = PluginOrder::new(vec![c.clone()]).unwrap_or_default();
    let host = BTreeSet::from([EventName::SystemStarted]);
    let without = Subscriptions::new(&order, [(a, &host)]);
    let subscriptions = without.clone().with_plugin_events(
        &order,
        [(b, &of_b, true), (a, &of_a, false), (c, &of_c, true)],
    );
    let subscriber = |extension: &ExtensionId, value: &str, observes| Subscriber {
        extension: extension.clone(),
        shape: shape(value),
        observes,
    };
    assert_eq!(
        subscriptions.subscribers(&viewed),
        [
            subscriber(c, "x", true),
            subscriber(a, "x", false),
            subscriber(b, "y", true),
        ]
    );
    assert_eq!(subscriptions.subscribers(&paid), [subscriber(b, "z", true)]);
    assert_eq!(subscriptions.subscribers(&event("other/shop:viewed")), []);
    assert_eq!(
        subscriptions.text(),
        "system.started acme/a\nacme/shop:paid acme/b\nacme/shop:viewed beta/c acme/a acme/b\n"
    );
    // Whatever order the plugins come in.
    let turned = without.clone().with_plugin_events(
        &order,
        [(c, &of_c, true), (a, &of_a, false), (b, &of_b, true)],
    );
    assert_eq!(turned, subscriptions);
    // Without any, nothing changes.
    let same = without.clone().with_plugin_events(&order, []);
    assert_eq!((same.text(), &same), (without.text(), &without));
    let only = Subscriptions::default().with_plugin_events(&order, [(a, &of_a, false)]);
    assert!(!only.is_empty() && only.none_for_requests());
}

/// specs/026-plugin-response-proposals US5.
#[test]
fn an_order_puts_those_it_names_first_for_every_event() {
    let names = ["acme/a", "acme/b", "beta/b", "other/c"];
    let ids: Vec<_> = names.into_iter().filter_map(id).collect();
    let events: BTreeSet<_> = EventName::ALL.iter().copied().collect();
    let order = |names: &[&str]| {
        let order = PluginOrder::new(names.iter().copied().filter_map(id).collect());
        let order = order.unwrap_or_default();
        let subscriptions = Subscriptions::new(&order, ids.iter().map(|id| (id, &events)));
        let all = EventName::ALL.iter().map(|event| {
            let handlers = subscriptions.handlers(*event).iter();
            handlers.map(ToString::to_string).collect::<Vec<_>>()
        });
        let all: BTreeSet<_> = all.collect();
        assert_eq!(all.len(), 1);
        all.into_iter().next().unwrap_or_default()
    };
    assert_eq!(order(&[]), names);
    // Also one that is not there.
    assert_eq!(
        order(&["other/c", "gone/away", "beta/b"]),
        ["other/c", "beta/b", "acme/a", "acme/b"]
    );
}

#[test]
fn an_order_names_each_plugin_once_and_not_too_many() {
    let new =
        |names: Vec<String>| PluginOrder::new(names.iter().filter_map(|name| id(name)).collect());
    let many = |count: usize| (0..count).map(|n| format!("acme/p{n}")).collect::<Vec<_>>();
    let most = new(many(PluginOrder::MAX));
    assert_eq!(most.map(|order| order.names().len()), Ok(PluginOrder::MAX));
    let max = PluginOrder::MAX;
    assert_eq!(
        new(many(max + 1)),
        Err((max, InvalidValue::TooMany { max }))
    );
    let twice = ["acme/a", "acme/b", "acme/a", "acme/b"].map(str::to_owned);
    assert_eq!(new(twice.to_vec()), Err((2, InvalidValue::Duplicate)));
}

/// A header name: one of the list, a forbidden one, or any other, in any case.
fn header_name() -> impl Strategy<Value = String> {
    let listed = proptest::sample::select(REQUEST_HEADERS.to_vec()).prop_map(str::to_owned);
    let forbidden = proptest::sample::select(FORBIDDEN.to_vec()).prop_map(str::to_owned);
    let other = "[a-zA-Z-]{1,20}";
    prop_oneof![listed, forbidden, other].prop_map(|name| {
        name.chars()
            .enumerate()
            .map(|(at, one)| {
                if at % 2 == 0 {
                    one.to_ascii_uppercase()
                } else {
                    one
                }
            })
            .collect()
    })
}

proptest! {
    #[test]
    fn any_request_gives_valid_json_within_the_limits_and_nothing_forbidden(
        method in "[A-Z]{1,10}",
        path in ".{0,6000}",
        query in proptest::option::of(".{0,6000}"),
        headers in proptest::collection::vec((header_name(), proptest::collection::vec(any::<u8>(), 0..6000)), 0..30),
    ) {
        let borrowed: Vec<(&str, &[u8])> = headers.iter().map(|(name, value)| (name.as_str(), value.as_slice())).collect();
        let event = Event::request(&method, &path, query.as_deref(), None, &borrowed);
        prop_assert!(event.data().len() <= EventLimits::EVENT);
        let data: Value = serde_json::from_str(event.data()).map_err(|error| TestCaseError::fail(error.to_string()))?;
        let passed: BTreeSet<String> = data["headers"].as_object().map_or_default(|one| one.keys().cloned().collect());
        for name in &passed {
            prop_assert!(REQUEST_HEADERS.contains(&name.as_str()), "{}", name);
        }
        let cut: Vec<String> = data["cut"].as_array().map_or_default(|one| one.iter().filter_map(|name| name.as_str().map(str::to_owned)).collect());
        prop_assert_eq!(cut.as_slice(), event.cut());
        for (key, value) in [("method", &method), ("path", &path)] {
            let kept = data[key].as_str().unwrap_or_default();
            prop_assert!(value.starts_with(kept));
            prop_assert_eq!(kept == value.as_str(), !cut.iter().any(|name| name == key));
        }
    }
}

#[test]
fn proposals_are_possible_while_a_request_can_still_be_answered_otherwise() {
    for call in [HostCall::ResponsePropose, HostCall::ScriptPropose] {
        for phase in Phase::ALL {
            assert_eq!(phase.allows(call), *phase == Phase::Propose, "{phase:?}");
        }
    }
    assert_eq!(HostCall::ResponsePropose.as_str(), "response.propose");
    assert_eq!(HostCall::ScriptPropose.as_str(), "script.propose");
}
