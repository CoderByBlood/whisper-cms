//! A server that runs in the test's process with fake answers.

#![expect(clippy::unwrap_used, reason = "test helpers: a failure fails the test")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use adapter_http::{Limits, Server, Stopped, Stopper};
use jiff::Timestamp;
use testkit::fakes::{FakeAnswers, FakeMetrics};
use testkit::http::{self, Connection, Reply};

/// Any free port of this machine.
pub const ANY: &str = "127.0.0.1:0";

/// Limits that tests of one limit change, and that the others never reach.
pub fn limits() -> Limits {
    Limits {
        finishing: Duration::from_secs(20),
        ..Limits::default()
    }
}

/// A running server, stopped at the end of its test.
pub struct Running {
    pub address: SocketAddr,
    pub stopper: Stopper,
    pub answers: Arc<FakeAnswers>,
    /// How often the clock was read; each reading is a second later than the one before.
    pub readings: Arc<AtomicI64>,
    server: Option<JoinHandle<Stopped>>,
}

impl Running {
    pub fn new(answers: FakeAnswers) -> Self {
        Self::within(limits(), answers)
    }

    pub fn within(limits: Limits, answers: FakeAnswers) -> Self {
        Self::of(Server::bind(ANY.parse().unwrap()).unwrap(), limits, answers)
    }

    pub fn of(server: Server, limits: Limits, answers: FakeAnswers) -> Self {
        let answers = Arc::new(answers);
        let metrics: &'static FakeMetrics = Box::leak(Box::default());
        let readings = Arc::new(AtomicI64::new(0));
        let (address, stopper) = (server.address(), server.stopper());
        let (asked, read) = (Arc::clone(&answers), Arc::clone(&readings));
        let clock = move || Timestamp::from_second(read.fetch_add(1, Ordering::Relaxed)).unwrap();
        let running = std::thread::spawn(move || server.run(limits, asked, clock, metrics));
        Self {
            address,
            stopper,
            answers,
            readings,
            server: Some(running),
        }
    }

    pub fn get(&self, target: &str) -> Reply {
        http::get(self.address, target).unwrap()
    }

    pub fn ask(&self, method: &str, target: &str, headers: &[&str]) -> Reply {
        http::ask(self.address, method, target, headers).unwrap()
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
