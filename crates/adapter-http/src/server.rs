//! Listening, accepting connections within limits, and stopping
//! (specs/018-server-runtime research R10 and R11).

use std::io;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::time::Duration;

use application::serving::Answers;
use application::telemetry::Metrics;
use jiff::Timestamp;
use tokio::net::TcpListener;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{Semaphore, watch};
use tokio::time::sleep;

use crate::connection;
use crate::respond::Site;
use crate::signals::{Signals, stop_at};

/// The most requests that are answered at the same moment; more wait.
const ANSWERING_THREADS: usize = 64;

/// What one visitor, or all of them together, may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The size of a request's head, in bytes; at least 8 KiB.
    pub head_bytes: usize,
    /// The time to send a request's head, and how long a connection may stay unused.
    pub head_time: Duration,
    /// How long an answer may wait for the visitor to read more of it.
    pub stalled: Duration,
    /// The open connections. More wait to be accepted.
    pub connections: u16,
    /// The time that requests in progress have to finish when the server stops.
    pub finishing: Duration,
    /// The wait before accepting again after the system could not open a connection.
    pub pause: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            head_bytes: 16 * 1024,
            head_time: Duration::from_secs(15),
            stalled: Duration::from_secs(30),
            connections: 1_000,
            finishing: Duration::from_secs(30),
            pause: Duration::from_millis(100),
        }
    }
}

/// An address that cannot be listened on.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("cannot listen on {address}: {reason}")]
pub struct BindError {
    /// The address.
    pub address: SocketAddr,
    /// The system's reason.
    pub reason: String,
}

/// Asks a server to stop. Asked again, the server does not wait for the requests in progress.
#[derive(Clone, Debug)]
pub struct Stopper(watch::Sender<usize>);

impl Stopper {
    /// Asks the server to stop.
    pub fn stop(&self) {
        self.0.send_modify(|times| *times += 1);
    }
}

/// How often a server was asked to stop.
#[derive(Clone, Debug)]
pub(crate) struct Asked(watch::Receiver<usize>);

impl Asked {
    /// Waits until the server was asked to stop `times` times.
    pub(crate) async fn times(&mut self, times: usize) {
        let _ = self.0.wait_for(|asked| *asked >= times).await;
    }

    /// Whether the server was asked to stop.
    pub(crate) fn finishing(&self) -> bool {
        *self.0.borrow() > 0
    }
}

/// How a server stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped {
    /// The connections that were closed before their answer was complete.
    pub closed: usize,
}

/// A server that listens. Connections wait until it runs.
#[derive(Debug)]
pub struct Server {
    runtime: Runtime,
    listener: TcpListener,
    address: SocketAddr,
    signals: Signals,
    stopper: Stopper,
}

impl Server {
    /// Listens on `listen`; port 0 lets the system choose one. From then on Ctrl+C, and the
    /// platform's other ways to end a program, stop the server instead of ending the process.
    ///
    /// # Errors
    ///
    /// [`BindError`].
    pub fn bind(listen: SocketAddr) -> Result<Self, BindError> {
        StdTcpListener::bind(listen)
            .and_then(Self::on)
            .map_err(|error| BindError {
                address: listen,
                reason: error.to_string(),
            })
    }

    /// Uses `listener`, which already listens, as [`bind`](Self::bind) does.
    ///
    /// # Errors
    ///
    /// The system's error when the listener cannot be used.
    pub fn on(listener: StdTcpListener) -> io::Result<Self> {
        Builder::new_multi_thread()
            .enable_all()
            .max_blocking_threads(ANSWERING_THREADS)
            .thread_name("whisper-http")
            .build()
            .and_then(|runtime| {
                // The listener and the signals belong to the runtime.
                let entered = runtime.enter();
                let parts = listener
                    .set_nonblocking(true)
                    .and_then(|()| listener.local_addr())
                    .and_then(|address| {
                        TcpListener::from_std(listener)
                            .and_then(|listener| Signals::new().map(|s| (address, listener, s)))
                    });
                drop(entered);
                parts.map(|(address, listener, signals)| Self {
                    runtime,
                    listener,
                    address,
                    signals,
                    stopper: Stopper(watch::Sender::new(0)),
                })
            })
    }

    /// The address it listens on, with the port that the system chose.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// Stops the server while it runs.
    #[must_use]
    pub fn stopper(&self) -> Stopper {
        self.stopper.clone()
    }

    /// Answers requests with `answers` until the server is asked to stop and has finished those in
    /// progress, within `limits`. `clock` is read once for each request.
    pub fn run<A, C, M>(self, limits: Limits, answers: Arc<A>, clock: C, metrics: M) -> Stopped
    where
        A: Answers,
        C: Fn() -> Timestamp + Send + Sync + 'static,
        M: Metrics + Send + Sync + 'static,
    {
        let asked = Asked(self.stopper.0.subscribe());
        let site = Arc::new(Site::new(answers, clock, metrics, asked.clone()));
        self.runtime.spawn(stop_at(self.signals, self.stopper));
        let closed = self
            .runtime
            .block_on(accept(self.listener, limits, site, asked));
        // Ends what is left without waiting for it.
        self.runtime.shutdown_background();
        Stopped { closed }
    }
}

/// Serves each connection in its own task until the server is `asked` to stop, then waits for
/// those still open. Gives how many it stopped waiting for.
async fn accept<A, C, M>(
    listener: TcpListener,
    limits: Limits,
    site: Arc<Site<A, C, M>>,
    mut asked: Asked,
) -> usize
where
    A: Answers,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    // A connection has a permit for as long as it is open.
    let open = Arc::new(Semaphore::new(usize::from(limits.connections)));
    loop {
        let next = async {
            let permit = Arc::clone(&open).acquire_owned().await;
            (permit, listener.accept().await)
        };
        let (permit, accepted) = tokio::select! {
            biased;
            () = asked.times(1) => break,
            next = next => next,
        };
        match accepted {
            Ok((stream, _)) => {
                let connection =
                    connection::serve(stream, limits, Arc::clone(&site), asked.clone());
                tokio::spawn(async move {
                    connection.await;
                    drop(permit);
                });
            }
            // Most often the system's limit of open files. It passes when connections close, and
            // accepting again at once would only keep the processor busy.
            Err(error) => {
                let error = error.to_string();
                tracing::warn!(error, "a connection could not be accepted");
                sleep(limits.pause).await;
            }
        }
    }
    // From here on the system refuses new connections.
    drop(listener);
    tokio::select! {
        biased;
        _ = open.acquire_many(u32::from(limits.connections)) => {}
        () = asked.times(2) => {}
        () = sleep(limits.finishing) => {}
    }
    usize::from(limits.connections).saturating_sub(open.available_permits())
}
