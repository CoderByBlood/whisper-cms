//! Listening, accepting connections within limits, and stopping
//! (specs/018-server-runtime research R10 and R11).

use std::io;
use std::net::{SocketAddr, TcpListener as StdTcpListener};
use std::sync::Arc;
use std::time::Duration;

use application::extensions::RequestPhases as _;
use application::serving::{Answers as _, Current as _};
use application::telemetry::Metrics;
use domain::ingress::TrustedProxies;
use domain::serving_way::LoopbackAddress;
use jiff::Timestamp;
use tokio::net::TcpListener;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::{Semaphore, watch};
use tokio::task::spawn_blocking;
use tokio::time::sleep;

use crate::connection;
use crate::endpoint::{self, Endpoints};
use crate::ingress::Ingress;
use crate::instance::Instances;
use crate::notice::{Notices, Receiving};
use crate::page::Room;
use crate::respond::{self, Site, Visit, connection_refused};
use crate::signals::{Signals, stop_at};
use crate::tls::ServingCertificates;

/// The most threads that answer requests. Searches and feeds wait for their turn on them, and so there are more
/// than pages that are made at the same moment.
pub(crate) const ANSWERING_THREADS: usize = 64;

/// What one visitor, or all of them together, may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The size of a request's head, in bytes; at least 8 KiB.
    pub head_bytes: usize,
    /// The length of an address with its query, in bytes.
    pub address_bytes: usize,
    /// The stated size of a request's body, in bytes. Only the messages to endpoints are read, each up
    /// to the limit of its endpoint, which is never larger.
    pub body_bytes: u64,
    /// The time to send a request's head, and how long a connection may stay unused.
    pub head_time: Duration,
    /// How long an answer may wait for the visitor to read more of it.
    pub stalled: Duration,
    /// The open connections. More wait to be accepted.
    pub connections: u16,
    /// The open connections of one visitor; more are closed. Trusted proxies may have any number.
    pub visitor_connections: u16,
    /// The visitors whose use of their allowance is remembered at the same time.
    pub visitors: usize,
    /// How often visitors who have their full allowance again are forgotten.
    pub forgetting: Duration,
    /// The time to greet and agree on encryption.
    pub handshake: Duration,
    /// The answers that are prepared for one visitor at the same moment; more wait.
    pub visitor_answers: usize,
    /// The answers to one visitor that are not wholly sent; more wait.
    pub visitor_unfinished: usize,
    /// The requests at the same moment over one connection of HTTP/2.
    pub streams: u32,
    /// The requests that one connection of HTTP/2 may cancel; more are too many if it finishes
    /// fewer.
    pub cancelled: usize,
    /// The requests of one connection of HTTP/2 that the server may have to give up because of the
    /// visitor's errors.
    pub own_resets: u16,
    /// The bytes that one connection of HTTP/2 may send besides those that its requests need.
    pub idle_bytes: u64,
    /// How long the answers over a connection of HTTP/2 may wait for the visitor to read more.
    pub unread: Duration,
    /// The bytes of pages that are being sent, to all visitors together; more wait.
    pub page_bytes: usize,
    /// The pages and files that are made ready at the same moment, for all visitors together; more wait, the
    /// first to come first. Searches and feeds do not count, as they have places of their own.
    pub pages: u16,
    /// The time that a message to an endpoint, or a notice, has to arrive.
    pub message_time: Duration,
    /// The bytes of messages to endpoints that are there, of all callers together; more are refused.
    pub messages: usize,
    /// The bytes of messages to endpoints that are there, of one caller; more are refused.
    pub visitor_messages: usize,
    /// The size of a notice of new commits, in bytes: what the hosts of repositories send at most.
    pub notice_bytes: u32,
    /// The notices that are read at the same moment; more are refused.
    pub notices: u16,
    /// The handlers of endpoints that run at the same moment; more wait.
    pub endpoint_places: u16,
    /// How long a request to an endpoint waits for its handler to have a place.
    pub endpoint_wait: Duration,
    /// The time that requests in progress have to finish when the server stops.
    pub finishing: Duration,
    /// The wait before accepting again after the system could not open a connection.
    pub pause: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        let pages = respond::pages();
        Self {
            head_bytes: 16 * 1024,
            address_bytes: 8 * 1024,
            body_bytes: 1024 * 1024,
            head_time: Duration::from_secs(15),
            stalled: Duration::from_secs(30),
            connections: 1_000,
            visitor_connections: 100,
            visitors: 200_000,
            forgetting: Duration::from_mins(1),
            handshake: Duration::from_secs(15),
            // A quarter, however few the machine can make at once.
            visitor_answers: usize::from(pages / 4),
            visitor_unfinished: 200,
            streams: 100,
            cancelled: 200,
            own_resets: 100,
            idle_bytes: 256 * 1024,
            unread: Duration::from_secs(30),
            page_bytes: 64 * 1024 * 1024,
            pages,
            message_time: Duration::from_secs(30),
            messages: 64 * 1024 * 1024,
            visitor_messages: 4 * 1024 * 1024,
            notice_bytes: 25 * 1024 * 1024,
            notices: 4,
            endpoint_places: endpoint::places(),
            endpoint_wait: Duration::from_secs(1),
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

/// Where a server listens, and what it does there (specs/019-ingress-controller research R13).
#[derive(Clone, Debug)]
pub enum Listening {
    /// The site in plain HTTP, for this machine only.
    SameMachine(LoopbackAddress),
    /// The site over HTTPS, for everyone.
    Encrypted {
        /// Where the site is.
        listen: SocketAddr,
        /// Where plain HTTP is answered with the way to the site, if anywhere.
        http: Option<SocketAddr>,
        /// What visitors are encrypted for with.
        certificates: ServingCertificates,
    },
    /// The site in plain HTTP, for trusted proxies and this machine only.
    BehindProxy(SocketAddr),
}

/// What a port does.
#[derive(Debug)]
pub(crate) enum Port {
    /// Serves the site in plain HTTP to this machine, and to trusted `proxies` if they may.
    Plain { proxies: bool },
    /// Serves the site over HTTPS.
    Encrypted { certificates: ServingCertificates },
    /// Sends everyone to the site, and proves to an authority who this is.
    Redirect { certificates: ServingCertificates },
}

/// A server that listens. Connections wait until it runs.
#[derive(Debug)]
pub struct Server {
    runtime: Runtime,
    listeners: Vec<(TcpListener, Port)>,
    address: SocketAddr,
    plain_address: Option<SocketAddr>,
    signals: Signals,
    stopper: Stopper,
    notices: Option<Notices>,
    trusted_proxies: TrustedProxies,
}

/// What listening on `address` gave.
fn bound<T>(address: SocketAddr, result: io::Result<T>) -> Result<T, BindError> {
    result.map_err(|error| BindError {
        address,
        reason: error.to_string(),
    })
}

impl Server {
    /// Listens as `listening` says, on every port or on none; port 0 lets the system choose one. From
    /// then on Ctrl+C, and the platform's other ways to end a program, stop the server instead of
    /// ending the process.
    ///
    /// # Errors
    ///
    /// [`BindError`].
    pub fn bind(listening: Listening) -> Result<Self, BindError> {
        let (address, ports) = match listening {
            Listening::SameMachine(address) => {
                let address = address.get();
                (address, vec![(address, Port::Plain { proxies: false })])
            }
            Listening::BehindProxy(address) => {
                (address, vec![(address, Port::Plain { proxies: true })])
            }
            Listening::Encrypted {
                listen,
                http,
                certificates,
            } => {
                let redirect = http.map(|http| {
                    let certificates = certificates.clone();
                    (http, Port::Redirect { certificates })
                });
                let site = Port::Encrypted { certificates };
                (
                    listen,
                    [(listen, site)].into_iter().chain(redirect).collect(),
                )
            }
        };
        ports
            .into_iter()
            .map(|(address, port)| {
                bound(address, StdTcpListener::bind(address)).map(|listener| (listener, port))
            })
            .collect::<Result<Vec<_>, _>>()
            .and_then(|ports| bound(address, Self::with(ports)))
    }

    /// Uses `listener`, which already listens, and serves the site there in plain HTTP to this machine
    /// only, whatever its address. Otherwise as [`bind`](Self::bind).
    ///
    /// # Errors
    ///
    /// The system's error when the listener cannot be used.
    pub fn on(listener: StdTcpListener) -> io::Result<Self> {
        Self::with(vec![(listener, Port::Plain { proxies: false })])
    }

    /// Uses the listeners of `ports`, of which the first is the site's.
    fn with(ports: Vec<(StdTcpListener, Port)>) -> io::Result<Self> {
        Builder::new_multi_thread()
            .enable_all()
            .max_blocking_threads(ANSWERING_THREADS)
            .thread_name("whisper-http")
            .build()
            .and_then(|runtime| {
                // The listeners and the signals belong to the runtime.
                let entered = runtime.enter();
                let ready = ports
                    .into_iter()
                    .map(|(listener, port)| {
                        listener
                            .set_nonblocking(true)
                            .and_then(|()| TcpListener::from_std(listener))
                            .map(|listener| (listener, port))
                    })
                    .collect::<io::Result<Vec<_>>>()
                    .and_then(|listeners| {
                        addresses(&listeners).and_then(|addresses| {
                            Signals::new().map(|signals| (listeners, addresses, signals))
                        })
                    });
                drop(entered);
                ready.map(|(listeners, (address, plain_address), signals)| Self {
                    runtime,
                    listeners,
                    address,
                    plain_address,
                    signals,
                    stopper: Stopper(watch::Sender::new(0)),
                    notices: None,
                    trusted_proxies: TrustedProxies::default(),
                })
            })
    }

    /// The address it listens on, with the port that the system chose.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The address where it answers plain HTTP with the way to the site, if there is one.
    #[must_use]
    pub const fn plain_address(&self) -> Option<SocketAddr> {
        self.plain_address
    }

    /// Takes `notices` too. Without them, nothing is at their address.
    #[must_use]
    pub fn taking(self, notices: Notices) -> Self {
        Self {
            notices: Some(notices),
            ..self
        }
    }

    /// Takes the word of `proxies` about the visitor, instead of that of this machine only.
    #[must_use]
    pub fn trusting(self, proxies: TrustedProxies) -> Self {
        Self {
            trusted_proxies: proxies,
            ..self
        }
    }

    /// Stops the server while it runs.
    #[must_use]
    pub fn stopper(&self) -> Stopper {
        self.stopper.clone()
    }

    /// Answers each request from the one of `instances` that is present when it comes, until the server is asked to stop and
    /// has finished those in progress, within `limits`. Its site is asked only for requests that pass the checks of the
    /// ingress controller, which goes by its rules, and not for the server's health; `clock` is read once for each of those.
    pub fn run<I, C, M>(self, limits: Limits, instances: I, clock: C, metrics: M) -> Stopped
    where
        I: Instances,
        C: Fn() -> Timestamp + Send + Sync + 'static,
        M: Metrics + Send + Sync + 'static,
    {
        let asked = Asked(self.stopper.0.subscribe());
        let ingress = Ingress::new(self.trusted_proxies, &limits);
        let forgetting = ingress.forgetting();
        self.runtime.spawn(forgetting.every(limits.forgetting));
        let room = Room::new(limits.page_bytes);
        let site = Site::new(
            instances,
            clock,
            metrics,
            asked.clone(),
            ingress,
            room,
            Endpoints::new(&limits),
            { self.notices }.map(|notices| Receiving::new(notices, &limits)),
            limits.pages,
        );
        self.runtime.spawn(stop_at(self.signals, self.stopper));
        let closed = self
            .runtime
            .block_on(accept(self.listeners, limits, Arc::new(site), asked));
        // Ends what is left without waiting for it.
        self.runtime.shutdown_background();
        Stopped { closed }
    }
}

/// Reports that a connection could not be accepted, most often for the system's limit of open files,
/// and waits for `pause`: it passes when connections close, and accepting again at once would only
/// keep the processor busy.
async fn not_accepted(error: &std::io::Error, pause: Duration) {
    let error = error.to_string();
    tracing::warn!(error, "a connection could not be accepted");
    sleep(pause).await;
}

/// The addresses of `listeners`: the site's, and that of the port beside it.
fn addresses(listeners: &[(TcpListener, Port)]) -> io::Result<(SocketAddr, Option<SocketAddr>)> {
    let mut addresses = listeners.iter().map(|(listener, _)| listener.local_addr());
    addresses
        .next()
        .unwrap_or(Err(io::Error::from(io::ErrorKind::AddrNotAvailable)))
        .and_then(|site| addresses.next().transpose().map(|plain| (site, plain)))
}

/// Serves each connection in its own task until the server is `asked` to stop, then tells the
/// phases of requests that it closes, and waits for them, the connections still open, and the
/// requests that are not yet finalized. Gives how many connections it stopped waiting for.
async fn accept<I, C, M>(
    listeners: Vec<(TcpListener, Port)>,
    limits: Limits,
    site: Arc<Site<I, C, M>>,
    mut asked: Asked,
) -> usize
where
    I: Instances,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    // A connection has a permit for as long as it is open, whichever port it came to.
    let open = Arc::new(Semaphore::new(usize::from(limits.connections)));
    let ports = listeners
        .into_iter()
        .map(|(listener, port)| {
            let (site, open, asked) = (Arc::clone(&site), Arc::clone(&open), asked.clone());
            tokio::spawn(accept_on(
                listener,
                Arc::new(port),
                limits,
                site,
                open,
                asked,
            ))
        })
        .collect::<Vec<_>>();
    asked.times(1).await;
    for port in ports {
        // From then on the system refuses new connections.
        let _ = port.await;
    }
    let (instance, moment) = (site.instances.last(), (site.clock)());
    let closing = spawn_blocking(move || {
        let now = instance.answers.now();
        instance
            .phases
            .closing(now.commit(), &now.reading(None, moment));
    });
    let finished = async {
        let _ = open.acquire_many(u32::from(limits.connections)).await;
        // No connection is left that could bring another request.
        site.finalized().await;
        let _ = closing.await;
    };
    tokio::select! {
        biased;
        () = finished => {}
        () = asked.times(2) => {}
        () = sleep(limits.finishing) => {}
    }
    usize::from(limits.connections).saturating_sub(open.available_permits())
}

/// Serves the connections that come to one `port`, until the server is `asked` to stop.
async fn accept_on<I, C, M>(
    listener: TcpListener,
    port: Arc<Port>,
    limits: Limits,
    site: Arc<Site<I, C, M>>,
    open: Arc<Semaphore>,
    mut asked: Asked,
) where
    I: Instances,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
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
            Ok((stream, peer)) => {
                let peer = peer.ip();
                // Without a place, the connection is closed here and its permit is free again.
                match site.ingress.place(peer, &port) {
                    Ok(place) => {
                        let visit = Visit {
                            site: Arc::clone(&site),
                            port: Arc::clone(&port),
                            peer,
                        };
                        let connection = connection::serve(stream, visit, limits, asked.clone());
                        tokio::spawn(async move {
                            connection.await;
                            drop((place, permit));
                        });
                    }
                    Err(reason) => connection_refused(&site.metrics, reason),
                }
            }
            Err(error) => not_accepted(&error, limits.pause).await,
        }
    }
}
