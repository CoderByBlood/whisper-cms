//! Which calls to services are taken, when they are made, and what becomes of them
//! (specs/028-outbound-network data-model.md, *A background call*; research R9 to R12). No test waits:
//! each gives the moments.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use application::extensions::SecretProblem;
use application::extensions::outbound::{
    AttemptId, Calls, Due, Ended, Origin, OutboundLoad, Ready, Reserved, ServiceKeys, ServiceTable,
    take_keys,
};
use application::secrets::SecretsError;
use domain::policy::ExtensionId;
use domain::secrets::{SecretName, SecretValue};
use domain::service::{
    CallFailure, CallRefusal, Service, ServiceAnswer, ServiceCall, ServiceGrant, ServiceGrants,
    ServiceHost, Services, Turn, WrittenKey, WrittenService, WrittenUser,
};
use testkit::fakes::{FakeOutbound, FakeShared};

use crate::support::packages::extension;

const MAIL: &str = "api.mail.example";
const PAY: &str = "pay.example:8443";
const FIRST: Origin = Origin::first(true);

fn host(text: &str) -> ServiceHost {
    ServiceHost::parse(text).unwrap()
}

fn seconds(count: u64) -> Duration {
    Duration::from_secs(count)
}

/// A plugin that declares `declared`, each with its key, and is granted `granted`.
fn plugin(
    id: &str,
    declared: &[(&str, Option<WrittenKey<'_>>)],
    granted: &[&str],
) -> (ExtensionId, Services, ServiceGrants) {
    let declared = declared.iter().map(|(name, key)| {
        let written = WrittenService {
            key: *key,
            ..WrittenService::default()
        };
        (host(name), Service::read(&written).unwrap())
    });
    let granted = granted.iter();
    let granted = granted.map(|name| ServiceGrant::of(host(name)).unwrap());
    (
        extension(id),
        Services::new(declared.collect()).unwrap(),
        ServiceGrants::new(granted.collect()).unwrap(),
    )
}

/// So many plugins, `acme/p00` and so on, that may each call [`MAIL`] and [`PAY`].
fn plugins(count: usize) -> FakeOutbound {
    let both = [(MAIL, None), (PAY, None)];
    let plugins = (0..count).map(|at| plugin(&format!("acme/p{at:02}"), &both, &[MAIL, PAY]));
    FakeOutbound::new(&ServiceTable::new(plugins), &ServiceKeys::default())
}

fn call_with(service: &str, more: &str, message: Vec<u8>) -> ServiceCall {
    let head = format!(r#"{{"service":"{service}","method":"POST","path":"/"{more}}}"#);
    ServiceCall::parse(head.as_bytes(), message).unwrap()
}

/// A call to [`MAIL`] with `note`, that can be repeated.
fn call(note: &str) -> ServiceCall {
    let more = format!(r#","repeat":true,"note":"{note}""#);
    call_with(MAIL, &more, b"hello".to_vec())
}

fn reserve<'a>(
    outbound: &'a FakeOutbound,
    id: &str,
    call: ServiceCall,
    now: Instant,
) -> Result<Reserved<'a, FakeShared<Calls>>, CallRefusal> {
    outbound.reserve(&extension(id), FIRST, 0, call, now)
}

fn hand_over(outbound: &FakeOutbound, id: &str, call: ServiceCall, now: Instant) {
    reserve(outbound, id, call, now).unwrap().commit();
}

fn refused(result: Result<Reserved<'_, FakeShared<Calls>>, CallRefusal>) -> Option<CallRefusal> {
    result.err()
}

fn answer(status: u16) -> ServiceAnswer {
    ServiceAnswer::new(status, Vec::new(), b"thanks".to_vec()).unwrap()
}

fn next_attempt(outbound: &FakeOutbound, now: Instant) -> Option<Ready> {
    match outbound.due(now) {
        Due::Attempt(ready) => Some(ready),
        _ => None,
    }
}

/// The attempts that are to be made at `now`.
fn attempts(outbound: &FakeOutbound, now: Instant) -> Vec<Ready> {
    std::iter::from_fn(|| next_attempt(outbound, now)).collect()
}

fn attempt(outbound: &FakeOutbound, now: Instant) -> Ready {
    next_attempt(outbound, now).unwrap()
}

fn ended(outbound: &FakeOutbound, now: Instant) -> Ended {
    match outbound.due(now) {
        Due::Ended(ended) => Some(ended),
        _ => None,
    }
    .unwrap()
}

/// Until when nothing is due.
fn nothing(outbound: &FakeOutbound, now: Instant) -> Option<Instant> {
    match outbound.due(now) {
        Due::Nothing(until) => Some(until),
        _ => None,
    }
    .unwrap()
}

fn notes(ready: &[Ready]) -> Vec<&str> {
    ready.iter().map(|one| one.call().note()).collect()
}

fn failure(ended: &Ended) -> Option<CallFailure> {
    ended.outcome().result().err()
}

#[test]
fn a_call_is_made_once_its_handler_came_to_its_end_and_told_when_it_ended() {
    let (outbound, now) = (plugins(1), Instant::now());
    let reserved = reserve(&outbound, "acme/p00", call("17"), now).unwrap();
    assert_eq!(nothing(&outbound, now), None);
    reserved.commit();
    let load = OutboundLoad {
        waiting: 1,
        held: 7,
    };
    assert_eq!(outbound.load(), load);

    let ready = attempt(&outbound, now);
    assert_eq!(ready.plugin(), &extension("acme/p00"));
    assert_eq!(ready.call().message(), b"hello");
    assert_eq!(ready.grant().host(), &host(MAIL));
    assert!(ready.key().is_none());
    assert_eq!((ready.time(), ready.repeats()), (seconds(30), false));
    assert_eq!(nothing(&outbound, now), None);

    outbound.ended(ready.id(), Ok(answer(200)), now + seconds(3));
    // Only the first word on an attempt counts.
    outbound.ended(ready.id(), Err(CallFailure::BrokenOff), now + seconds(4));
    let ended = ended(&outbound, now + seconds(5));
    assert_eq!(ended.plugin(), &extension("acme/p00"));
    assert_eq!((ended.number(), ended.attempts()), (0, 1));
    assert_eq!(ended.time(), seconds(3));
    assert_eq!(ended.outcome().content(), b"thanks");
    assert!(ended.outcome().to_json().contains(r#""note":"17""#));
    assert!(ended.origin().of_a_request());
    assert_eq!(outbound.load().held, 7);
    outbound.gone(ended);
    assert_eq!(outbound.load(), OutboundLoad::default());
    assert_eq!(nothing(&outbound, now), None);
}

/// FR-006: nothing is made of a handler that failed, and its room is free again.
#[test]
fn nothing_is_made_of_a_handler_that_failed() {
    let (outbound, now) = (plugins(1), Instant::now());
    let large = || call_with(MAIL, "", vec![0; 1 << 20]);
    for _ in 0..50 {
        let four: Vec<_> = (0..4)
            .map(|_| reserve(&outbound, "acme/p00", large(), now).unwrap())
            .collect();
        assert_eq!(
            refused(reserve(&outbound, "acme/p00", large(), now)),
            Some(CallRefusal::Room)
        );
        drop(four);
    }
    assert_eq!(outbound.load(), OutboundLoad::default());
    assert_eq!(nothing(&outbound, now), None);
}

#[test]
fn only_a_declared_and_granted_service_is_called_and_nobody_sets_the_header_of_its_key() {
    let key = |header| WrittenKey {
        header: Some(header),
        secret: Some("mail"),
        ..WrittenKey::default()
    };
    let declared = [(MAIL, Some(key("X-Api-Key"))), (PAY, None)];
    let table = ServiceTable::new([
        plugin("acme/shop", &declared, &[MAIL, "other.example"]),
        plugin("acme/till", &declared, &["other.example"]),
    ]);
    assert_eq!(table.plugins().count(), 1);
    assert!(!table.is_empty());
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let now = Instant::now();
    let to = |id: &str, service, headers: &str| {
        let call = call_with(service, headers, Vec::new());
        refused(reserve(&outbound, id, call, now))
    };
    assert_eq!(to("acme/shop", MAIL, ""), None);
    let own = r#","headers":[["X-Other","1"]]"#;
    assert_eq!(to("acme/shop", MAIL, own), None);
    let kept = r#","headers":[["x-API-key","1"]]"#;
    assert_eq!(to("acme/shop", MAIL, kept), Some(CallRefusal::Malformed));
    let refusal = Some(CallRefusal::Service);
    assert_eq!(to("acme/shop", PAY, ""), refusal);
    assert_eq!(to("acme/shop", "other.example", ""), refusal);
    assert_eq!(to("acme/till", MAIL, ""), refusal);
    assert_eq!(to("acme/gone", MAIL, ""), refusal);
}

#[test]
fn a_plugin_is_told_the_number_that_its_service_has_in_the_manifest() {
    let declared = [("a.example", None), (MAIL, None), (PAY, None)];
    let table = ServiceTable::new([plugin("acme/shop", &declared, &[PAY])]);
    let outbound = FakeOutbound::new(&table, &ServiceKeys::default());
    let now = Instant::now();
    hand_over(&outbound, "acme/shop", call_with(PAY, "", Vec::new()), now);
    let ready = attempt(&outbound, now);
    outbound.ended(ready.id(), Ok(answer(200)), now);
    assert_eq!(ended(&outbound, now).number(), 2);
}

/// FR-013: a call may follow from another, five in all.
#[test]
fn a_chain_has_five_calls_and_no_sixth() {
    let (outbound, now) = (plugins(1), Instant::now());
    let mut origin = Origin::first(false);
    for _ in 0..5 {
        let reserved = outbound.reserve(&extension("acme/p00"), origin, 0, call(""), now);
        reserved.unwrap().commit();
        let ready = attempt(&outbound, now);
        outbound.ended(ready.id(), Ok(answer(200)), now);
        let ended = ended(&outbound, now);
        origin = ended.origin();
        assert!(!origin.of_a_request());
        outbound.gone(ended);
    }
    let sixth = outbound.reserve(&extension("acme/p00"), origin, 0, call(""), now);
    assert_eq!(refused(sixth), Some(CallRefusal::Chain));
}

#[test]
fn plugins_take_turns_and_each_keeps_the_order_of_its_calls() {
    let (outbound, now) = (plugins(3), Instant::now());
    for (id, note) in [
        ("00", "a"),
        ("00", "b"),
        ("00", "c"),
        ("02", "x"),
        ("01", "m"),
        ("02", "y"),
    ] {
        hand_over(&outbound, &format!("acme/p{id}"), call(note), now);
    }
    let made = attempts(&outbound, now);
    assert_eq!(notes(&made), ["a", "m", "x", "b", "y", "c"]);
}

/// Research R11: how many are under way depends only on how many plugins there are.
#[test]
fn each_plugin_has_a_share_that_no_other_can_take() {
    for (count, under_way, held) in [
        (1, 4, 4 << 20),
        (4, 4, 4 << 20),
        (16, 1, 2 << 20),
        (40, 1, 1_280 << 10),
    ] {
        let (outbound, now) = (plugins(count), Instant::now());
        let part = 256 << 10;
        let handed_over = |id: &str| {
            let calls = (0..64).take_while(|_| {
                let call = call_with(MAIL, "", vec![0; part]);
                let reserved = reserve(&outbound, id, call, now);
                reserved.map(Reserved::commit).is_ok()
            });
            calls.count()
        };
        assert_eq!(handed_over("acme/p00") * part, held, "{count}");
        let first = attempts(&outbound, now);
        assert_eq!(first.len(), under_way, "{count}");
        if count > 1 {
            assert_eq!(handed_over("acme/p01") * part, held, "{count}");
            assert_eq!(attempts(&outbound, now).len(), under_way, "{count}");
        }
        // Its place is taken until its handler ran.
        let id = first.first().map(Ready::id).unwrap();
        outbound.ended(id, Ok(answer(200)), now);
        let ended = ended(&outbound, now);
        assert_eq!(nothing(&outbound, now), None);
        outbound.gone(ended);
        assert_eq!(attempts(&outbound, now).len(), 1, "{count}");
    }
}

#[test]
fn only_so_many_calls_wait_and_a_handler_hands_over_sixteen() {
    let (outbound, now) = (plugins(2), Instant::now());
    let id = extension("acme/p00");
    assert!(outbound.reserve(&id, FIRST, 15, call(""), now).is_ok());
    let seventeenth = outbound.reserve(&id, FIRST, 16, call(""), now);
    assert_eq!(refused(seventeenth), Some(CallRefusal::Room));
    for _ in 0..63 {
        hand_over(&outbound, "acme/p00", call(""), now);
    }
    let last = reserve(&outbound, "acme/p00", call(""), now).unwrap();
    let refusal = Some(CallRefusal::Room);
    assert_eq!(
        refused(reserve(&outbound, "acme/p00", call(""), now)),
        refusal
    );
    last.commit();
    assert_eq!(
        refused(reserve(&outbound, "acme/p00", call(""), now)),
        refusal
    );
    assert!(reserve(&outbound, "acme/p01", call(""), now).is_ok());
}

/// Answers every call of the only plugin at `now` with success, and tells it.
fn answer_all(outbound: &FakeOutbound, now: Instant) {
    loop {
        match outbound.due(now) {
            Due::Attempt(ready) => outbound.ended(ready.id(), Ok(answer(200)), now),
            Due::Ended(ended) => outbound.gone(ended),
            Due::Turned(_) => (),
            Due::Nothing(_) => return,
        }
    }
}

#[test]
fn a_plugin_makes_120_calls_in_a_minute() {
    let (outbound, now) = (plugins(1), Instant::now());
    for at in 0..119 {
        let now = now + seconds(at / 4);
        hand_over(&outbound, "acme/p00", call(""), now);
        answer_all(&outbound, now);
    }
    let later = now + seconds(59);
    // One of a handler that still runs counts, and no longer when that failed.
    let last = reserve(&outbound, "acme/p00", call(""), later).unwrap();
    let refusal = Some(CallRefusal::Minute);
    assert_eq!(
        refused(reserve(&outbound, "acme/p00", call(""), later)),
        refusal
    );
    drop(last);
    hand_over(&outbound, "acme/p00", call(""), later);
    assert_eq!(
        refused(reserve(&outbound, "acme/p00", call(""), later)),
        refusal
    );
    assert!(reserve(&outbound, "acme/p00", call(""), now + seconds(60)).is_ok());
}

/// Ends the only attempt at `now` with `result`.
fn fail(outbound: &FakeOutbound, now: Instant, result: Result<ServiceAnswer, CallFailure>) {
    let ready = attempt(outbound, now);
    outbound.ended(ready.id(), result, now);
}

/// FR-023: after 2 and after 10 seconds, and then its plugin is told of the last failure.
#[test]
fn a_call_that_can_be_repeated_is_tried_three_times() {
    let (outbound, now) = (plugins(1), Instant::now());
    hand_over(&outbound, "acme/p00", call("first"), now);
    fail(&outbound, now, Err(CallFailure::BrokenOff));
    let second = now + seconds(2);
    assert_eq!(nothing(&outbound, now), Some(second));
    assert_eq!(outbound.load().waiting, 1);
    // One that came later need not wait for it.
    hand_over(&outbound, "acme/p00", call("second"), now);
    let ready = attempt(&outbound, now);
    assert_eq!(ready.call().note(), "second");
    let ready = attempt(&outbound, second);
    assert_eq!((ready.call().note(), ready.repeats()), ("first", true));
    outbound.ended(ready.id(), Ok(answer(503)), second);
    let third = second + seconds(10);
    assert_eq!(nothing(&outbound, second), Some(third));
    fail(&outbound, third, Ok(answer(502)));
    let ended = ended(&outbound, third);
    assert_eq!(ended.attempts(), 3);
    assert_eq!(ended.time(), seconds(12));
    let status = ended.outcome().result().map(ServiceAnswer::status);
    assert_eq!(status, Ok(502));
}

#[test]
fn a_call_that_cannot_be_repeated_is_tried_again_only_if_it_did_not_arrive() {
    let now = Instant::now();
    let never = [
        CallFailure::TimedOut { sent: true },
        CallFailure::BrokenOff,
        CallFailure::BadAnswer,
        CallFailure::NotPermitted,
        CallFailure::GaveKey,
        CallFailure::TooLarge,
    ];
    let once = call_with(MAIL, "", Vec::new());
    for reason in never {
        let outbound = plugins(1);
        hand_over(&outbound, "acme/p00", once.clone(), now);
        fail(&outbound, now, Err(reason));
        assert_eq!(failure(&ended(&outbound, now)), Some(reason));
    }
    for reason in [
        CallFailure::NoConnection,
        CallFailure::TimedOut { sent: false },
    ] {
        let outbound = plugins(1);
        hand_over(&outbound, "acme/p00", once.clone(), now);
        fail(&outbound, now, Err(reason));
        assert_eq!(nothing(&outbound, now), Some(now + seconds(2)));
    }
    // A service that does not answer now is asked again only if that does no harm.
    let outbound = plugins(1);
    hand_over(&outbound, "acme/p00", once, now);
    fail(&outbound, now, Ok(answer(503)));
    assert_eq!(ended(&outbound, now).attempts(), 1);
}

/// Hands over so many calls that cannot be repeated, lets each fail, and gives what that changed.
fn break_down(outbound: &FakeOutbound, count: usize, now: Instant) -> Vec<Turn> {
    let mut turns = Vec::new();
    for _ in 0..count {
        hand_over(outbound, "acme/p00", call_with(MAIL, "", Vec::new()), now);
        fail(outbound, now, Err(CallFailure::BrokenOff));
        loop {
            match outbound.due(now) {
                Due::Turned(turned) => turns.push(turned.turn),
                Due::Ended(ended) => outbound.gone(ended),
                Due::Attempt(_) | Due::Nothing(_) => break,
            }
        }
    }
    turns
}

fn turn(outbound: &FakeOutbound, now: Instant) -> Turn {
    let turned = match outbound.due(now) {
        Due::Turned(turned) => Some(turned),
        _ => None,
    };
    let turned = turned.unwrap();
    assert_eq!(turned.plugin, extension("acme/p00"));
    assert_eq!(turned.service, host(MAIL));
    turned.turn
}

/// FR-022: after 5 failures nothing is sent for 30 seconds, and then one call decides.
#[test]
fn a_service_that_fails_is_paused_for_the_plugin_and_for_nobody_else() {
    let (outbound, now) = (plugins(2), Instant::now());
    assert_eq!(break_down(&outbound, 4, now), []);
    hand_over(&outbound, "acme/p00", call_with(MAIL, "", Vec::new()), now);
    fail(&outbound, now, Ok(answer(500)));
    assert_eq!(turn(&outbound, now), Turn::Paused(seconds(30)));
    outbound.gone(ended(&outbound, now));

    // Without being sent, with its own room, and with another service as usual.
    hand_over(&outbound, "acme/p00", call(""), now);
    let paused = ended(&outbound, now);
    assert_eq!(failure(&paused), Some(CallFailure::Paused));
    assert_eq!((paused.attempts(), paused.time()), (0, Duration::ZERO));
    outbound.gone(paused);
    hand_over(&outbound, "acme/p00", call_with(PAY, "", Vec::new()), now);
    hand_over(&outbound, "acme/p01", call(""), now);
    assert_eq!(attempts(&outbound, now).len(), 2);

    let after = now + seconds(30);
    hand_over(&outbound, "acme/p00", call("tries"), after);
    hand_over(&outbound, "acme/p00", call("waits"), after);
    let ready = attempt(&outbound, after);
    let paused = ended(&outbound, after);
    assert_eq!(failure(&paused), Some(CallFailure::Paused));
    outbound.ended(ready.id(), Ok(answer(200)), after);
    assert_eq!(turn(&outbound, after), Turn::Works);
}

/// Research R10: a repeat that comes due while the service is paused is not made, and the call ends with
/// what came of its last attempt; one after the pause may be the one that decides.
#[test]
fn a_repeat_during_a_pause_ends_the_call_with_its_last_result() {
    let (outbound, now) = (plugins(1), Instant::now());
    hand_over(&outbound, "acme/p00", call("again"), now);
    fail(&outbound, now, Err(CallFailure::TimedOut { sent: true }));
    let paused = [Turn::Paused(seconds(30))];
    assert_eq!(break_down(&outbound, 4, now), paused);
    let ended = ended(&outbound, now + seconds(2));
    assert_eq!(failure(&ended), Some(CallFailure::TimedOut { sent: true }));
    assert_eq!(ended.attempts(), 1);

    let outbound = plugins(1);
    hand_over(&outbound, "acme/p00", call("again"), now);
    fail(&outbound, now, Err(CallFailure::BrokenOff));
    assert_eq!(break_down(&outbound, 4, now), paused);
    let after = now + seconds(31);
    let ready = attempt(&outbound, after);
    assert!(ready.repeats());
    outbound.ended(ready.id(), Ok(answer(200)), after);
    assert_eq!(turn(&outbound, after), Turn::Works);
}

/// Research R12: nothing begins after a stop, and what is left is counted.
#[test]
fn a_stop_loses_what_is_left_and_says_how_much() {
    let (outbound, now) = (plugins(2), Instant::now());
    for note in ["ended", "under way", "again"] {
        hand_over(&outbound, "acme/p00", call(note), now);
    }
    let ready = attempts(&outbound, now);
    let ids: Vec<AttemptId> = ready.iter().map(Ready::id).collect();
    let [first, second, third]: [AttemptId; 3] = ids.try_into().unwrap();
    outbound.ended(first, Ok(answer(200)), now);
    outbound.ended(third, Err(CallFailure::NotFound), now);
    hand_over(&outbound, "acme/p01", call("waits"), now);
    let running = reserve(&outbound, "acme/p01", call(""), now).unwrap();
    let lost: BTreeMap<_, _> = [(extension("acme/p00"), 3), (extension("acme/p01"), 1)].into();
    assert_eq!(outbound.stop(), lost);

    outbound.ended(second, Ok(answer(200)), now);
    running.commit();
    let after = now + seconds(60);
    assert_eq!(nothing(&outbound, after), None);
    assert_eq!(
        refused(reserve(&outbound, "acme/p01", call(""), now)),
        Some(CallRefusal::Room)
    );
    assert!(!outbound.rest(None));
    assert_eq!(outbound.stop(), BTreeMap::new());
}

#[test]
fn who_rests_is_woken_by_calls_and_answers_and_at_the_moment_it_named() {
    let (outbound, now) = (plugins(1), Instant::now());
    assert!(outbound.rest(Some(now)));
    let soon = Instant::now() + Duration::from_millis(20);
    assert!(outbound.rest(Some(soon)));
    assert!(Instant::now() >= soon);
    std::thread::scope(|scope| {
        let rests = scope.spawn(|| outbound.rest(None));
        std::thread::sleep(Duration::from_millis(20));
        hand_over(&outbound, "acme/p00", call(""), now);
        assert!(rests.join().unwrap());
    });
    let ready = attempt(&outbound, now);
    outbound.ended(ready.id(), Ok(answer(200)), now);
    assert!(outbound.rest(None));
}

/// What [`take_keys`] gives for the secrets that `read` knows, and what it asked for.
fn taking(
    table: &ServiceTable,
    read: impl Fn(&str) -> Result<SecretValue, SecretsError>,
) -> (FakeOutbound, Vec<(String, String, bool)>, Vec<String>) {
    let asked = RefCell::new(Vec::new());
    let (keys, warnings) = take_keys(table, |name: &SecretName| {
        asked.borrow_mut().push(name.to_string());
        read(name.as_str())
    });
    let warnings = warnings.into_iter().map(|one| {
        let unfit = matches!(one.problem, SecretProblem::Unfit(_));
        (one.service.to_string(), one.secret.to_string(), unfit)
    });
    let warnings = warnings.collect();
    (
        FakeOutbound::new(table, &keys),
        warnings,
        asked.into_inner(),
    )
}

#[test]
fn keys_are_read_once_and_go_with_the_calls() {
    let bearer = WrittenKey {
        bearer: Some("mail"),
        ..WrittenKey::default()
    };
    let user = WrittenKey {
        user: Some(WrittenUser("api")),
        secret: Some("mail"),
        ..WrittenKey::default()
    };
    let declared = [
        (MAIL, Some(bearer)),
        (PAY, Some(user)),
        ("free.example", None),
        ("other.example", Some(bearer)),
    ];
    let table = ServiceTable::new([plugin("acme/shop", &declared, &[MAIL, PAY, "free.example"])]);
    let secret = |_: &str| Ok(SecretValue::new(b"open-sesame".to_vec()).unwrap());
    let (outbound, warnings, asked) = taking(&table, secret);
    assert_eq!(asked, ["plugin.acme.shop.mail"]);
    assert_eq!(warnings, []);
    let now = Instant::now();
    for service in [MAIL, PAY, "free.example"] {
        hand_over(
            &outbound,
            "acme/shop",
            call_with(service, "", Vec::new()),
            now,
        );
    }
    let sent: Vec<_> = attempts(&outbound, now)
        .iter()
        .map(|ready| ready.key().map(|key| key.value().to_owned()))
        .collect();
    let expected = ["Bearer open-sesame", "Basic YXBpOm9wZW4tc2VzYW1l"].map(str::to_owned);
    let [bearer, basic] = expected.map(Some);
    assert_eq!(sent, [bearer, basic, None]);
}

#[test]
fn a_call_without_its_key_is_not_made() {
    let key = |name| WrittenKey {
        bearer: Some(name),
        ..WrittenKey::default()
    };
    let declared = [(MAIL, Some(key("mail"))), (PAY, Some(key("pay")))];
    let table = ServiceTable::new([plugin("acme/shop", &declared, &[MAIL, PAY])]);
    let (outbound, warnings, _) = taking(&table, |name| {
        if name.ends_with("mail") {
            Ok(SecretValue::new(b"short".to_vec()).unwrap())
        } else {
            Err(SecretsError::WrongKey)
        }
    });
    let expected = [
        (MAIL, "plugin.acme.shop.mail", true),
        (PAY, "plugin.acme.shop.pay", false),
    ];
    let expected =
        expected.map(|(service, secret, unfit)| (service.to_owned(), secret.to_owned(), unfit));
    assert_eq!(warnings, expected);
    // It says nothing of the service, which is never paused for it.
    let now = Instant::now();
    for _ in 0..6 {
        hand_over(&outbound, "acme/shop", call_with(MAIL, "", Vec::new()), now);
        let ended = ended(&outbound, now);
        assert_eq!(failure(&ended), Some(CallFailure::NoKey));
        outbound.gone(ended);
    }

    let none = ServiceTable::new([plugin("acme/shop", &[(MAIL, None)], &[MAIL])]);
    let (_, warnings, asked) = taking(&none, |_| Err(SecretsError::WrongKey));
    assert_eq!((warnings.len(), asked.len()), (0, 0));
}
