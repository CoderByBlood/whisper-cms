//! Which instance judges, answers, and finalizes a request when it is exchanged meanwhile: the one of its beginning, whole
//! (specs/040-blue-green-swaps US2, FR-007, research R2 and R7).

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use adapter_http::{Instance, Instances, Limits, Listening, Server, ServingCertificates};
use application::certificates::CertificateUse as _;
use application::live::{Live, Present};
use application::serving::Current as _;
use domain::address::RequestPath;
use domain::configuration::BaseAddress;
use domain::ingress::{RateLimit, TrustedProxies};
use domain::media::MediaPath;
use testkit::certificates::TestAuthority;
use testkit::fakes::{Doing, Driven, FakeAnswers, FakeRequestPhases, FakeShared, Gate, page};
use testkit::http::{Connection, Reply, get};
use testkit::http2::{Http2, Windows};

use crate::endpoints::{PLACE, answered, phases};
use crate::support::{ANY, Rules, limits, rules, same_machine, started};

type One = Instance<Arc<FakeAnswers>, FakeRequestPhases>;

/// Instances that the test exchanges, or that are exchanged right after a request took one.
#[derive(Clone)]
struct Exchanged(Arc<Mutex<Turns>>);

/// The present instance, and what takes its place once it was taken.
type Turns = (Arc<One>, Vec<Arc<One>>);

impl Exchanged {
    fn new(first: One) -> Self {
        Self(Arc::new(Mutex::new((Arc::new(first), Vec::new()))))
    }

    /// Answers from `next` from now on, and gives the former one.
    fn exchange(&self, next: One) -> Arc<One> {
        std::mem::replace(&mut self.0.lock().unwrap().0, Arc::new(next))
    }

    /// Answers from `next` once somebody took the present one.
    fn then(&self, next: One) {
        self.0.lock().unwrap().1.push(Arc::new(next));
    }
}

impl Instances for Exchanged {
    type Answers = Arc<FakeAnswers>;
    type Phases = FakeRequestPhases;

    fn present(&self) -> Arc<One> {
        let mut both = self.0.lock().unwrap();
        let taken = Arc::clone(&both.0);
        if let Some(next) = both.1.pop() {
            both.0 = next;
        }
        taken
    }
}

/// The phases of an instance named `name`, which says so in a header, and at an endpoint.
fn named(name: &str) -> Arc<FakeRequestPhases> {
    let phases = phases(None);
    phases.doing(Doing {
        trace: vec![("x-by", name.to_owned())],
        ..Doing::default()
    });
    phases.serve(answered(r#"{"type":"text/plain"}"#, name.as_bytes()));
    Arc::new(phases)
}

/// An instance that goes by `rules`, whose pages, headers, and endpoint say `name`.
fn instance(name: &str, rules: &Rules) -> One {
    let answers = FakeAnswers::default().with("/", page(name));
    Instance::new(Arc::new(answers), named(name), rules.of_site())
}

/// The rules of the instance `b`: search engines are kept out.
fn others() -> Rules {
    Rules {
        kept_out: true,
        ..rules()
    }
}

/// Runs `test` with the address of a server of `instances`.
fn serving(instances: &Exchanged, limits: Limits, test: impl FnOnce(SocketAddr)) {
    let server = Server::bind(same_machine()).unwrap();
    let server = server.trusting(TrustedProxies::new(Vec::new()).unwrap());
    let (_, address, stopper, running) = started(server, limits, instances.clone());
    test(address);
    stopper.stop();
    running.join().unwrap();
}

/// Which instance made each part of `reply`: its page, a header of its plugins, and one of its rules.
fn made(reply: &Reply) -> (String, Option<&str>, bool) {
    let body = String::from_utf8_lossy(&reply.body).into_owned();
    (
        body,
        reply.header("x-by"),
        reply.header("x-robots-tag").is_some(),
    )
}

fn all_of(name: &str) -> (String, Option<&str>, bool) {
    (name.to_owned(), Some(name), name == "b")
}

const ASKING: &str = "GET / HTTP/1.1\r\nHost: a\r\n\r\n";

#[test]
fn a_request_is_judged_and_answered_by_the_instance_of_its_beginning() {
    let instances = Exchanged::new(instance("a", &rules()));
    // Another is present before anything was decided about the first request.
    instances.then(instance("b", &others()));
    serving(&instances, limits(), |address| {
        let mut kept = Connection::open(address).unwrap();
        for name in ["a", "b", "b"] {
            kept.send(ASKING).unwrap();
            assert_eq!(made(&kept.answer().unwrap()), all_of(name));
        }
        let endpoint = &format!("{PLACE}events.ics");
        instances.then(instance("a", &rules()));
        assert_eq!(get(address, endpoint).unwrap().body, b"b");
        assert_eq!(get(address, endpoint).unwrap().body, b"a");
        // One without endpoints has nothing there.
        let bare = Instance::new(
            Arc::new(FakeAnswers::default()),
            Arc::new(FakeRequestPhases::default()),
            rules().of_site(),
        );
        instances.exchange(bare);
        assert_eq!(get(address, endpoint).unwrap().status, 404);
    });
}

#[test]
fn an_instance_is_finished_once_its_last_request_is_finalized() {
    let gate = Gate::default();
    let answers = FakeAnswers::default().with("/", page("a"));
    let old = named("a");
    let first = Instance::new(
        Arc::new(answers.waiting("/slow", &gate)),
        Arc::clone(&old),
        rules().of_site(),
    );
    let finalizing = Gate::default();
    old.hold(&finalizing);
    let instances = Exchanged::new(first);
    serving(&instances, limits(), |address| {
        let mut slow = Connection::open(address).unwrap();
        slow.send(&ASKING.replace("GET /", "GET /slow")).unwrap();
        gate.reached(1);
        let former = instances.exchange(instance("b", &others()));
        // Others do not wait for it.
        assert_eq!(made(&get(address, "/").unwrap()), all_of("b"));
        let trace = Arc::downgrade(&former);
        let finishing = former.finishing();
        drop(former);
        assert!(!finishing.wait(Duration::from_millis(50)));
        gate.open();
        assert_eq!(slow.answer().unwrap().header("x-by"), Some("a"));
        // It was answered, but its plugins do not know yet what was sent.
        finalizing.reached(1);
        let waiting = std::thread::spawn(move || finishing.wait(Duration::from_secs(20)));
        std::thread::sleep(Duration::from_millis(50));
        assert!(!waiting.is_finished());
        finalizing.open();
        assert!(waiting.join().unwrap());
        assert!(trace.upgrade().is_none());
        let last = old.driven().pop();
        assert!(matches!(last, Some(Driven::Finalized(0, _))), "{last:?}");
    });
    // The server closed with the one that was present.
    assert!(!old.driven().contains(&Driven::Closing));
}

/// A download that takes longer than anybody waits keeps its file, and nothing of the instance. Its plugins are not told of
/// its end any more, and what the visitor asks for next is answered by the present instance.
#[test]
fn a_download_goes_on_without_its_instance() {
    let length = 20_000_000;
    let base = BaseAddress::parse("https://example.com/").unwrap();
    let name = RequestPath::parse("/media/a.txt", &base).unwrap();
    let kind = MediaPath::of(&name).unwrap().media_type();
    let answers = FakeAnswers::default().with_file("/large", &vec![b'a'; length], kind);
    let old = named("a");
    let instances = Exchanged::new(Instance::new(
        Arc::new(answers),
        Arc::clone(&old),
        rules().of_site(),
    ));
    serving(&instances, limits(), |address| {
        let mut slow = Connection::open(address).unwrap();
        slow.send(&ASKING.replace("GET /", "GET /large")).unwrap();
        let head = slow.head().unwrap();
        let former = instances.exchange(instance("b", &others()));
        let trace = Arc::downgrade(&former);
        let finishing = former.finishing();
        drop(former);
        // Nobody has the site, but it is known that somebody still loads something.
        assert!(trace.upgrade().is_none());
        assert!(!finishing.wait(Duration::from_millis(50)));
        // It takes too long, so its plugins are gone from now on.
        drop(old);
        let body = slow.body(&head).unwrap();
        assert!(body.len() == length && body.iter().all(|byte| *byte == b'a'));
        slow.send(ASKING).unwrap();
        assert_eq!(made(&slow.answer().unwrap()), all_of("b"));
        assert!(finishing.wait(Duration::from_secs(20)));
    });
}

/// Whoever waits for the end is told at once that nobody is to wait, or that the time is over.
#[test]
fn nobody_waits_longer_than_wanted() {
    let kept = Arc::new(instance("a", &rules()));
    let finishing = kept.finishing();
    let began = Instant::now();
    assert!(!finishing.wait(Duration::from_millis(20)));
    assert!(began.elapsed() >= Duration::from_millis(20));
    let other = finishing.clone();
    let waiting = std::thread::spawn(move || other.wait(Duration::from_mins(5)));
    finishing.hurry();
    assert!(!waiting.join().unwrap());
    // From then on nobody waits, until it is gone, and that is final.
    assert!(!finishing.wait(Duration::from_mins(5)));
    drop(kept);
    assert!(finishing.wait(Duration::ZERO));
    finishing.hurry();
    assert!(finishing.wait(Duration::ZERO));
    assert!(began.elapsed() < Duration::from_mins(1));
    assert_eq!(format!("{finishing:?}"), "Finishing { .. }");
}

/// A server that stops tells the plugins of the one that is present then, and no other takes its place.
#[test]
fn no_instance_follows_once_the_server_stops() {
    let instances = LiveInstances::new(Arc::new(instance("a", &rules())));
    let server = Server::bind(same_machine()).unwrap();
    let (_, address, stopper, running) = started(server, limits(), instances.clone());
    assert_eq!(made(&get(address, "/").unwrap()), all_of("a"));
    let second = Arc::new(instance("b", &others()));
    let phases = Arc::clone(second.phases());
    let first = instances.exchange(second).unwrap();
    assert_eq!(made(&get(address, "/").unwrap()), all_of("b"));
    stopper.stop();
    running.join().unwrap();
    assert!(instances.exchange(Arc::clone(&first)).is_none());
    // It is told while the last requests are finalized, so either may come first.
    assert!(phases.driven().contains(&Driven::Closing));
    assert!(!first.phases().driven().contains(&Driven::Closing));
    assert!(Arc::ptr_eq(&first.answers().now(), first.answers()));
}

type LiveInstances = Live<One, FakeShared<Present<One>>>;

#[test]
fn many_exchanges_refuse_no_request_and_mix_no_answer() {
    let instances = Exchanged::new(instance("a", &rules()));
    let many = Rules {
        rate_limit: None,
        ..rules()
    };
    instances.exchange(instance("a", &many));
    serving(&instances, limits(), |address| {
        std::thread::scope(|scope| {
            let visitors: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(move || {
                        let mut kept = Connection::open(address).unwrap();
                        for _ in 0..200 {
                            kept.send(ASKING).unwrap();
                            let reply = kept.answer().unwrap();
                            let name = String::from_utf8_lossy(&reply.body).into_owned();
                            assert_eq!(made(&reply), all_of(&name));
                        }
                    })
                })
                .collect();
            for name in ["b", "a"].into_iter().cycle().take(100) {
                let kept_out = name == "b";
                let rules = Rules {
                    kept_out,
                    ..many.clone()
                };
                let former = instances.exchange(instance(name, &rules));
                let finishing = former.finishing();
                drop(former);
                assert!(finishing.wait(Duration::from_secs(20)));
            }
            for visitor in visitors {
                visitor.join().unwrap();
            }
        });
    });
}

#[test]
fn a_used_up_allowance_stays_so_and_the_new_limit_holds_at_once() {
    let limited = |burst: Option<i64>| Rules {
        rate_limit: burst.map(|burst| RateLimit::new(1, Some(burst)).unwrap()),
        ..rules()
    };
    let instances = Exchanged::new(instance("a", &limited(Some(2))));
    serving(&instances, limits(), |address| {
        let status = || get(address, "/").unwrap().status;
        assert_eq!([status(), status(), status()], [200, 200, 429]);
        instances.exchange(instance("b", &limited(Some(2))));
        assert_eq!(status(), 429);
        // Three are allowed now, of which two were used.
        instances.exchange(instance("b", &limited(Some(3))));
        assert_eq!([status(), status()], [200, 429]);
        instances.exchange(instance("b", &limited(None)));
        assert_eq!([status(), status()], [200, 200]);
        instances.exchange(instance("b", &limited(Some(3))));
        assert_eq!(status(), 429);
    });
}

/// The site moves to another address: connections stay, and each request and greeting is held against the names that
/// the site has when it comes.
#[test]
fn a_new_address_holds_for_the_next_request_and_the_next_greeting() {
    let (old, new) = ("example.com", "example.org");
    let authority = TestAuthority::new().unwrap();
    let certificates = ServingCertificates::default();
    let pair = authority.valid(&[old, "www.example.com", new]).unwrap();
    certificates.put_in_use(&pair).unwrap();
    let listening = Listening::Encrypted {
        listen: ANY.parse().unwrap(),
        http: Some(ANY.parse().unwrap()),
        certificates,
    };
    let server = Server::bind(listening).unwrap();
    let plain = server.plain_address().unwrap();
    let instances = Exchanged::new(instance("a", &rules()));
    let (_, address, stopper, running) = started(server, limits(), instances.clone());
    let client = |protocol| authority.client(rustls::ALL_VERSIONS, &[protocol]).unwrap();
    let open = |name| Connection::encrypted(address, name, &client("http/1.1"));
    assert!(open(new).is_err());
    let mut kept = open(old).unwrap();
    let browser = Http2::open(address, old, &client("h2"), Windows::DEFAULT).unwrap();
    let mut ask = |name: &str| {
        kept.send(&format!("GET / HTTP/1.1\r\nHost: {name}\r\n\r\n"))
            .unwrap();
        let first = kept.answer().unwrap().status;
        let second = browser.ask("GET", &format!("https://{name}/"), &[]);
        [first, second.unwrap().status]
    };
    assert_eq!((ask(old), ask(new)), ([200; 2], [421; 2]));
    let moved = Rules {
        base_address: BaseAddress::parse("https://example.org/").unwrap(),
        ..rules()
    };
    instances.exchange(instance("b", &moved));
    assert_eq!((ask(old), ask(new)), ([421; 2], [200; 2]));
    assert!(open(new).is_ok());
    assert!(open(old).is_err());
    let sent = get(plain, "/").unwrap();
    assert_eq!(sent.header("location"), Some("https://example.org/"));
    stopper.stop();
    running.join().unwrap();
}
