//! Which addresses are called (research R5, R6; FR-004, FR-008).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::IpAddr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use adapter_outbound::OutboundServices;
use application::extensions::outbound::ServiceCaller;
use domain::service::CallFailure;
use rustls::pki_types::CertificateDer;
use testkit::certificates::TestAuthority;
use testkit::service::{Answering, TestService};

use crate::support::{Attempted, Names, attempt, client, grant, result};

const NAME: &str = "api.mail.example";
const GET: &str = r#""method":"GET","path":"/","seconds":7"#;

fn address(text: &str) -> IpAddr {
    text.parse().unwrap()
}

/// What comes of calls to [`NAME`] on the port of a service that is here, one for each list of addresses
/// to which the name leads. `internal` is what the grant says. Gives also how many calls the service got.
fn calls(found: &[&[&str]], internal: bool) -> (Vec<Attempted>, usize) {
    let service = TestService::start([Answering::Echo], None).unwrap();
    let names = Names {
        known: [(NAME, lists(found))].into(),
        ..Names::default()
    };
    let client = client(&TestAuthority::new().unwrap(), names.clone());
    let host = format!("{NAME}:{}", service.address().port());
    let results = found.iter().map(|_| {
        let ready = attempt(&grant(&host, internal, !internal), None, GET, b"");
        result(&client, ready)
    });
    let results = results.collect();
    // Each call looks the name up once.
    assert_eq!(names.asked.lock().unwrap().len(), found.len());
    (results, service.connections())
}

fn lists(found: &[&[&str]]) -> Vec<Vec<IpAddr>> {
    let list = |list: &&[&str]| list.iter().map(|one| address(one)).collect();
    found.iter().map(list).collect()
}

#[test]
fn a_name_that_leads_into_the_own_network_is_not_called() {
    let inside: &[&[&str]] = &[
        &["127.0.0.1"],
        &["::1", "127.0.0.1"],
        &["::ffff:127.0.0.1"],
        &["10.0.0.7", "169.254.169.254", "192.168.0.1", "fd00::1"],
    ];
    let (results, connections) = calls(inside, false);
    for result in results {
        assert_eq!(result, Err(CallFailure::NotPermitted));
    }
    assert_eq!(connections, 0);
}

/// Of mixed addresses only the public ones are called, and here nobody answers at those.
#[test]
fn of_mixed_addresses_only_the_public_ones_are_called() {
    let (results, connections) = calls(&[&["127.0.0.1", "2001:4860:ffff::1"]], false);
    let result = results.into_iter().next().unwrap();
    assert!(
        matches!(
            result,
            Err(CallFailure::NoConnection | CallFailure::BadCertificate)
        ),
        "{result:?}"
    );
    assert_eq!(connections, 0);
}

/// The address that was checked is the one that is called, whatever the name leads to later.
#[test]
fn a_name_that_changes_is_checked_for_each_call() {
    let (results, connections) = calls(&[&["127.0.0.1"], &[], &["127.0.0.1"]], true);
    let results: Vec<_> = results
        .into_iter()
        .map(|one| one.map(|answer| answer.status()))
        .collect();
    assert_eq!(results, [Ok(200), Err(CallFailure::NotFound), Ok(200)]);
    assert_eq!(connections, 2);
}

/// Nobody listens at the first addresses; the fourth is tried, and the fifth is not.
#[test]
fn at_most_four_addresses_are_tried() {
    let nobody = ["::1", "::1", "::1"];
    let fourth = [&nobody[..], &["127.0.0.1"]].concat();
    let fifth = [&nobody[..], &["::1", "127.0.0.1"]].concat();
    let (results, connections) = calls(&[&fourth, &fifth], true);
    let results: Vec<_> = results
        .into_iter()
        .map(|one| one.map(|answer| answer.status()))
        .collect();
    assert_eq!(results, [Ok(200), Err(CallFailure::NoConnection)]);
    assert_eq!(connections, 1);
}

/// An internal host may be an address, and nothing is looked up then.
#[test]
fn an_address_is_not_looked_up() {
    let service = TestService::start([Answering::Echo], None).unwrap();
    let names = Names::default();
    let client = client(&TestAuthority::new().unwrap(), names.clone());
    let host = service.address().to_string();
    let answer = result(&client, attempt(&grant(&host, true, false), None, GET, b""));
    assert_eq!(answer.unwrap().content(), b"GET /\n");
    assert_eq!(service.received()[0].header("host"), [host.as_str()]);
    assert_eq!(names.asked.lock().unwrap().len(), 0);
}

/// The system finds this machine, and says when there is nothing.
#[test]
fn the_system_is_asked_by_default() {
    let service = TestService::start([Answering::Echo], None).unwrap();
    let client = OutboundServices::new(None, Vec::new());
    let host = format!("localhost:{}", service.address().port());
    let answer = result(&client, attempt(&grant(&host, true, false), None, GET, b""));
    assert_eq!(answer.unwrap().status(), 200);
    let nowhere = attempt(&grant("nowhere.invalid", false, true), None, GET, b"");
    assert_eq!(result(&client, nowhere), Err(CallFailure::NotFound));
}

/// A port of which nobody takes connections any more: the time of all addresses together ends.
#[test]
fn it_takes_at_most_five_seconds_to_find_nobody() {
    // An address for documentation, to which nothing is routed.
    let silent = [["192.0.2.1"; 4].as_slice()];
    let began = Instant::now();
    let (results, _) = calls(&silent, true);
    assert_eq!(results, [Err(CallFailure::NoConnection)]);
    assert!(began.elapsed() < Duration::from_millis(6_500));
}

/// What is under way ends with the client, which says so, and nobody waits for it.
#[test]
fn a_client_that_is_dropped_does_not_wait() {
    let service = TestService::start([Answering::Silent], None).unwrap();
    let client = client(&TestAuthority::new().unwrap(), Names::here(&[NAME]));
    let host = format!("{NAME}:{}", service.address().port());
    let (sender, receiver) = mpsc::channel();
    let ready = attempt(&grant(&host, true, false), None, GET, b"");
    client.call(ready, move |result| drop(sender.send(result)));
    let began = Instant::now();
    drop(client);
    let told = receiver.recv_timeout(Duration::from_secs(5));
    assert_eq!(told, Ok(Err(CallFailure::BrokenOff)));
    assert!(began.elapsed() < Duration::from_secs(3));
}

/// Without certificates to trust, only what is not encrypted can be called.
#[test]
fn a_client_without_certificates_says_so() {
    let service = TestService::start([Answering::Echo], None).unwrap();
    let garbage = CertificateDer::from(b"no certificate".to_vec());
    let client = OutboundServices::with_lookup(None, vec![garbage], Names::here(&[NAME]));
    assert!(client.problem().is_some());
    let host = format!("{NAME}:{}", service.address().port());
    let status = |encrypted| {
        let ready = attempt(&grant(&host, true, encrypted), None, GET, b"");
        result(&client, ready).map(|answer| answer.status())
    };
    assert_eq!(status(true), Err(CallFailure::BadCertificate));
    assert_eq!(status(false), Ok(200));
}
