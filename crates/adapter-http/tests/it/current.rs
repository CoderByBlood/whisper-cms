//! Which state of the site answers a request when it is exchanged meanwhile: the one of its beginning, whole
//! (specs/039-live-content-updates US2; FR-020, FR-021, research R7).

#![expect(clippy::unwrap_used, reason = "a test fails by panicking")]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use adapter_http::{Instance, Server};
use application::serving::Current;
use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::media::MediaPath;
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::{Connection, get};

use crate::support::{limits, rules, same_machine};

/// More than the system keeps for a visitor who does not read.
const LENGTH: usize = 20_000_000;

/// A site whose state is exchanged by the test, or right after each request took it.
#[derive(Clone)]
struct Exchanged {
    present: Arc<Mutex<Arc<FakeAnswers>>>,
    next: Arc<Mutex<Vec<FakeAnswers>>>,
    taken: Arc<AtomicUsize>,
}

impl Exchanged {
    fn new(first: FakeAnswers) -> Self {
        Self {
            present: Arc::new(Mutex::new(Arc::new(first))),
            next: Arc::default(),
            taken: Arc::default(),
        }
    }

    /// Answers from `next` from now on; gives a trace of the former state.
    fn exchange(&self, next: FakeAnswers) -> Weak<FakeAnswers> {
        let former = std::mem::replace(&mut *self.present.lock().unwrap(), Arc::new(next));
        Arc::downgrade(&former)
    }
}

impl Current for Exchanged {
    type Answers = FakeAnswers;

    fn now(&self) -> Arc<FakeAnswers> {
        self.taken.fetch_add(1, Ordering::SeqCst);
        let present = Arc::clone(&self.present.lock().unwrap());
        if let Some(next) = self.next.lock().unwrap().pop() {
            self.exchange(next);
        }
        present
    }
}

/// A state in which everything is made of `letter`: a page, a small file, and a large one.
fn state(letter: u8) -> FakeAnswers {
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let text = RequestPath::parse("/media/a.txt", &base).unwrap();
    let kind = MediaPath::of(&text).unwrap().media_type();
    let bytes = |length| vec![letter; length];
    FakeAnswers::default()
        .with_file("/small", &bytes(100), kind)
        .with_file("/large", &bytes(LENGTH), kind)
}

/// Runs `test` with the address of a server of `site`.
fn serving(site: &Exchanged, test: impl FnOnce(std::net::SocketAddr)) {
    let server = Server::bind(same_machine()).unwrap();
    let (address, stopper) = (server.address(), server.stopper());
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let phases = Arc::new(FakeRequestPhases::default());
    let instance = Arc::new(Instance::new(site.clone(), phases, rules().of_site()));
    // The site itself is not for a log.
    let shown = format!("{instance:?}");
    assert!(shown.starts_with("Instance { rules: ") && shown.ends_with(", .. }"));
    let clock = || Timestamp::UNIX_EPOCH;
    let running = std::thread::spawn(move || server.run(limits(), instance, clock, metrics));
    test(address);
    stopper.stop();
    running.join().unwrap();
}

/// Whether nobody has the state of `trace` any more, or will within a few seconds.
fn is_gone(trace: &Weak<FakeAnswers>) -> bool {
    let began = Instant::now();
    while trace.strong_count() > 0 && began.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(5));
    }
    trace.strong_count() == 0
}

#[test]
fn a_request_is_answered_from_the_state_of_its_beginning() {
    let site = Exchanged::new(state(b'a'));
    // The state is another one as soon as the first request has taken it, before anything was found in it.
    site.next.lock().unwrap().push(state(b'b'));
    serving(&site, |address| {
        let first = get(address, "/small").unwrap();
        assert_eq!((first.status, first.body), (200, vec![b'a'; 100]));
        let second = get(address, "/small").unwrap();
        assert_eq!((second.status, second.body), (200, vec![b'b'; 100]));
        // It was asked for once for each request, however much the answer took from it.
        assert_eq!(site.taken.load(Ordering::SeqCst), 2);
    });
}

#[test]
fn a_download_goes_on_from_the_former_state_which_is_gone_afterwards() {
    let site = Exchanged::new(state(b'a'));
    serving(&site, |address| {
        let mut slow = Connection::open(address).unwrap();
        slow.send("GET /large HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        let head = slow.head().unwrap();
        assert_eq!(head.header("content-length"), Some("20000000"));
        let former = site.exchange(state(b'b'));
        // Others get the new one at once.
        assert_eq!(get(address, "/small").unwrap().body, [b'b'; 100]);
        let body = slow.body(&head).unwrap();
        assert!(body.len() == LENGTH && body.iter().all(|byte| *byte == b'a'));
        assert!(is_gone(&former));
        // The same connection is not bound to it.
        slow.send("GET /small HTTP/1.1\r\nHost: a\r\n\r\n").unwrap();
        assert_eq!(slow.answer().unwrap().body, [b'b'; 100]);
    });
}

#[test]
fn many_exchanges_refuse_no_request_and_mix_no_answer() {
    let site = Exchanged::new(state(b'a'));
    serving(&site, |address| {
        std::thread::scope(|scope| {
            let visitors: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(move || {
                        let mut connection = Connection::open(address).unwrap();
                        for _ in 0..200 {
                            let request = "GET /small HTTP/1.1\r\nHost: a\r\n\r\n";
                            connection.send(request).unwrap();
                            let reply = connection.answer().unwrap();
                            assert_eq!((reply.status, reply.body.len()), (200, 100));
                            let first = reply.body.first();
                            assert!(reply.body.iter().all(|byte| Some(byte) == first));
                        }
                    })
                })
                .collect();
            let mut traces = Vec::new();
            for letter in (b'a'..=b'z').cycle().take(100) {
                traces.push(site.exchange(state(letter)));
            }
            for visitor in visitors {
                visitor.join().unwrap();
            }
            assert!(traces.iter().all(is_gone));
        });
    });
}
