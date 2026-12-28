//! A server that runs in the test's process with fake answers.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use adapter_http::{
    IngressRules, Instance, Instances, Limits, Listening, Notices, Server, ServingCertificates,
    Stopped, Stopper,
};
use application::certificates::CertificateUse;
use domain::configuration::BaseAddress;
use domain::ingress::{CorsRules, RateLimit, TrustedProxies};
use domain::serving_way::{HostName, LoopbackAddress};
use jiff::Timestamp;
use rustls::ClientConfig;
use testkit::certificates::TestAuthority;
use testkit::fakes::{FakeAnswers, FakeMetrics, FakeRequestPhases};
use testkit::http::{self, Connection, Reply};
use testkit::http2::{Http2, Windows};

/// Any free port of this machine.
pub const ANY: &str = "127.0.0.1:0";

/// Any free port of this machine, for this machine.
pub fn same_machine() -> Listening {
    Listening::SameMachine(LoopbackAddress::new(ANY.parse().unwrap()).unwrap())
}

/// The host of the site.
pub const HOST: &str = "example.com";

/// Another host that leads to the site.
pub const OTHER_HOST: &str = "www.example.com";

/// A site over HTTPS, with a plain port beside it, and how its visitors reach it.
pub struct Encrypted {
    pub site: Running,
    pub plain: SocketAddr,
    pub certificates: ServingCertificates,
    pub authority: TestAuthority,
}

impl Encrypted {
    pub fn new(answers: FakeAnswers) -> Self {
        Self::by(rules(), limits(), answers)
    }

    pub fn by(rules: Rules, limits: Limits, answers: FakeAnswers) -> Self {
        let authority = TestAuthority::new().unwrap();
        let certificates = ServingCertificates::default();
        let pair = authority.valid(&[HOST, OTHER_HOST]).unwrap();
        certificates.put_in_use(&pair).unwrap();
        Self::with(certificates, authority, rules, limits, answers)
    }

    pub fn with(
        certificates: ServingCertificates,
        authority: TestAuthority,
        rules: Rules,
        limits: Limits,
        answers: FakeAnswers,
    ) -> Self {
        let phases = FakeRequestPhases::default();
        Self::phased(certificates, authority, rules, limits, answers, phases)
    }

    /// One whose requests are driven through `phases`.
    pub fn serving(rules: Rules, limits: Limits, phases: FakeRequestPhases) -> Self {
        let authority = TestAuthority::new().unwrap();
        let certificates = ServingCertificates::default();
        let pair = authority.valid(&[HOST, OTHER_HOST]).unwrap();
        certificates.put_in_use(&pair).unwrap();
        let answers = FakeAnswers::default();
        Self::phased(certificates, authority, rules, limits, answers, phases)
    }

    /// One that takes `notices`.
    pub fn taking(notices: Notices) -> Self {
        let authority = TestAuthority::new().unwrap();
        let certificates = ServingCertificates::default();
        let pair = authority.valid(&[HOST, OTHER_HOST]).unwrap();
        certificates.put_in_use(&pair).unwrap();
        let listening = Self::listening(&certificates);
        let server = Server::bind(listening).unwrap().taking(notices);
        Self {
            plain: server.plain_address().unwrap(),
            site: Running::of(server, limits(), FakeAnswers::default()),
            certificates,
            authority,
        }
    }

    fn listening(certificates: &ServingCertificates) -> Listening {
        Listening::Encrypted {
            listen: ANY.parse().unwrap(),
            http: Some(ANY.parse().unwrap()),
            certificates: certificates.clone(),
        }
    }

    fn phased(
        certificates: ServingCertificates,
        authority: TestAuthority,
        rules: Rules,
        limits: Limits,
        answers: FakeAnswers,
        phases: FakeRequestPhases,
    ) -> Self {
        let server = Server::bind(Self::listening(&certificates)).unwrap();
        let plain = server.plain_address().unwrap();
        Self {
            site: Running::phased(server, limits, rules, answers, phases),
            plain,
            certificates,
            authority,
        }
    }

    /// How a browser encrypts that speaks one of `protocols`.
    pub fn client(&self, protocols: &[&str]) -> Arc<ClientConfig> {
        self.authority
            .client(rustls::ALL_VERSIONS, protocols)
            .unwrap()
    }

    /// A connection of HTTP/1.1 that asked for `name`.
    pub fn connect(&self, name: &str) -> std::io::Result<Connection> {
        Connection::encrypted(self.site.address, name, &self.client(&["http/1.1"]))
    }

    /// A connection of HTTP/2.
    pub fn http2(&self) -> Http2 {
        Http2::open(
            self.site.address,
            HOST,
            &self.client(&["h2"]),
            Windows::DEFAULT,
        )
        .unwrap()
    }

    /// The answer over HTTPS to `text`, sent as it is.
    pub fn raw(&self, text: &str) -> Reply {
        let mut connection = self.connect(HOST).unwrap();
        connection.send(text).unwrap();
        if text.starts_with("HEAD") {
            connection.head().unwrap()
        } else {
            connection.answer().unwrap()
        }
    }
}

/// Limits that tests of one limit change, and that the others never reach.
pub fn limits() -> Limits {
    Limits {
        finishing: Duration::from_secs(20),
        ..Limits::default()
    }
}

/// What a server goes by: whom it trusts, and the rules of its site.
#[derive(Clone)]
pub struct Rules {
    pub trusted_proxies: TrustedProxies,
    pub rate_limit: Option<RateLimit>,
    pub cors: CorsRules,
    pub base_address: BaseAddress,
    pub kept_out: bool,
}

impl Rules {
    /// Those of the site, which also has [`OTHER_HOST`].
    pub fn of_site(&self) -> IngressRules {
        IngressRules {
            rate_limit: self.rate_limit,
            cors: self.cors.clone(),
            base_address: self.base_address.clone(),
            additional_hosts: vec![HostName::parse(OTHER_HOST).unwrap()],
            kept_out: self.kept_out,
        }
    }
}

/// The rules of a site that sets none.
pub fn rules() -> Rules {
    Rules {
        trusted_proxies: TrustedProxies::default(),
        rate_limit: Some(RateLimit::default()),
        cors: CorsRules::default(),
        base_address: BaseAddress::parse("https://example.com/").unwrap(),
        kept_out: false,
    }
}

/// A running server, stopped at the end of its test.
pub struct Running {
    pub address: SocketAddr,
    pub stopper: Stopper,
    pub answers: Arc<FakeAnswers>,
    /// The phases that each request was driven through.
    pub phases: Arc<FakeRequestPhases>,
    /// How often the clock was read; each reading is a second later than the one before.
    pub readings: Arc<AtomicI64>,
    server: Option<JoinHandle<Stopped>>,
}

impl Running {
    pub fn new(answers: FakeAnswers) -> Self {
        Self::within(limits(), answers)
    }

    pub fn within(limits: Limits, answers: FakeAnswers) -> Self {
        Self::of(Server::bind(same_machine()).unwrap(), limits, answers)
    }

    pub fn of(server: Server, limits: Limits, answers: FakeAnswers) -> Self {
        Self::ruled(server, limits, rules(), answers)
    }

    pub fn by(rules: Rules, limits: Limits, answers: FakeAnswers) -> Self {
        let server = Server::bind(same_machine()).unwrap();
        Self::ruled(server, limits, rules, answers)
    }

    pub fn ruled(server: Server, limits: Limits, rules: Rules, answers: FakeAnswers) -> Self {
        let phases = FakeRequestPhases::default();
        Self::phased(server, limits, rules, answers, phases)
    }

    /// One whose requests are driven through `phases`.
    pub fn serving(rules: Rules, limits: Limits, phases: FakeRequestPhases) -> Self {
        let server = Server::bind(same_machine()).unwrap();
        Self::phased(server, limits, rules, FakeAnswers::default(), phases)
    }

    fn phased(
        server: Server,
        limits: Limits,
        rules: Rules,
        answers: FakeAnswers,
        phases: FakeRequestPhases,
    ) -> Self {
        let answers = Arc::new(answers);
        let phases = Arc::new(phases);
        let instance = Instance::new(Arc::clone(&answers), Arc::clone(&phases), rules.of_site());
        let server = server.trusting(rules.trusted_proxies);
        let (readings, address, stopper, server) = started(server, limits, Arc::new(instance));
        Self {
            address,
            stopper,
            answers,
            phases,
            readings,
            server: Some(server),
        }
    }

    pub fn get(&self, target: &str) -> Reply {
        http::get(self.address, target).unwrap()
    }

    pub fn ask(&self, method: &str, target: &str, headers: &[&str]) -> Reply {
        http::ask(self.address, method, target, headers).unwrap()
    }

    /// How often the site was asked for something.
    pub fn asked(&self) -> usize {
        self.answers.asked().len()
    }

    /// A connection that asked for `path`.
    pub fn asking(&self, path: &str) -> Connection {
        let mut connection = Connection::open(self.address).unwrap();
        connection
            .send(&format!("GET {path} HTTP/1.1\r\nHost: a\r\n\r\n"))
            .unwrap();
        connection
    }

    /// Waits until the server has stopped.
    pub fn stopped(mut self) -> Stopped {
        self.server.take().unwrap().join().unwrap()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopper.stop();
        self.stopper.stop();
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

/// How often the clock of a server was read, its address, what stops it, and what it runs in.
type Started = (Arc<AtomicI64>, SocketAddr, Stopper, JoinHandle<Stopped>);

/// Runs `server` with `instances`.
pub fn started(server: Server, limits: Limits, instances: impl Instances) -> Started {
    let metrics: &'static FakeMetrics = Box::leak(Box::default());
    let readings = Arc::new(AtomicI64::new(0));
    let (address, stopper) = (server.address(), server.stopper());
    let read = Arc::clone(&readings);
    let clock = move || Timestamp::from_second(read.fetch_add(1, Ordering::Relaxed)).unwrap();
    let running = std::thread::spawn(move || server.run(limits, instances, clock, metrics));
    (readings, address, stopper, running)
}
