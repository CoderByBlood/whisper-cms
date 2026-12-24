//! A service of somebody else for tests: it takes calls on a loopback port, keeps them as they came, and
//! answers what a test gives it, also what no real service would.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use domain::certificate::CertificatePair;
use rustls::crypto::aws_lc_rs::default_provider;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

/// How long a service waits for anything.
const PATIENCE: Duration = Duration::from_secs(20);

/// A call as it came.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Received {
    /// Its first line.
    pub line: String,
    /// Its headers in order, their names in lower case.
    pub headers: Vec<(String, String)>,
    /// Its message.
    pub message: Vec<u8>,
}

impl Received {
    /// The values of the header `name`, in lower case.
    #[must_use]
    pub fn header(&self, name: &str) -> Vec<&str> {
        let named = self.headers.iter().filter(|(one, _)| one == name);
        named.map(|(_, value)| value.as_str()).collect()
    }
}

/// What a service does with a call.
#[derive(Clone, Debug)]
pub enum Answering {
    /// Answers 200 with the method, a space, the path, a line break, and the message.
    Echo,
    /// Sends these bytes, one after the other with the time between them, and ends.
    Say(Vec<Vec<u8>>, Duration),
    /// Sends the first bytes, then the others again and again until nobody listens.
    Endless(Vec<u8>, Vec<u8>),
    /// Says nothing, and keeps the connection.
    Silent,
}

impl Answering {
    /// An answer with this `status`, such as `200 OK`, `headers`, each with its line end, and `content`.
    #[must_use]
    pub fn with(status: &str, headers: &str, content: &[u8]) -> Self {
        let length = content.len();
        let head = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\n\r\n");
        Self::Say(vec![[head.as_bytes(), content].concat()], Duration::ZERO)
    }
}

/// What the threads of a service share.
#[derive(Debug)]
struct Shared {
    encryption: Option<Arc<ServerConfig>>,
    /// The answers, one after the other; the last one is given again and again.
    answers: Mutex<Vec<Answering>>,
    received: Mutex<Vec<Received>>,
    connections: Mutex<Vec<TcpStream>>,
    stop: AtomicBool,
}

/// A running service, which ends when it is dropped.
#[derive(Debug)]
pub struct TestService {
    address: SocketAddr,
    shared: Arc<Shared>,
    accepting: Option<JoinHandle<()>>,
}

impl TestService {
    /// A service that gives `answers`, one after the other, and the last one again and again. It
    /// encrypts with `pair`, if there is one. `None` when the system gives no port.
    #[must_use]
    pub fn start(
        answers: impl IntoIterator<Item = Answering>,
        pair: Option<&CertificatePair>,
    ) -> Option<Self> {
        let encryption = pair.map_or(Some(None), |pair| encryption(pair).map(Some));
        let (encryption, (listener, address)) = encryption.zip(listen())?;
        let shared = Arc::new(Shared {
            encryption,
            answers: Mutex::new(answers.into_iter().collect()),
            received: Mutex::default(),
            connections: Mutex::default(),
            stop: AtomicBool::new(false),
        });
        let accepting = thread::spawn({
            let shared = Arc::clone(&shared);
            move || accept(&listener, &shared)
        });
        Some(Self {
            address,
            shared,
            accepting: Some(accepting),
        })
    }

    /// Where it is.
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        self.address
    }

    /// The calls that it got so far.
    #[must_use]
    pub fn received(&self) -> Vec<Received> {
        lock(&self.shared.received).clone()
    }

    /// How many connections were made to it.
    #[must_use]
    pub fn connections(&self) -> usize {
        lock(&self.shared.connections).len()
    }
}

impl Drop for TestService {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // Wakes the thread that accepts.
        drop(TcpStream::connect(self.address));
        for connection in lock(&self.shared.connections).iter() {
            let _ = connection.shutdown(Shutdown::Both);
        }
        let _ = self.accepting.take().map(JoinHandle::join);
    }
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A free port of this machine, unless the system gives none.
pub(crate) fn listen() -> Option<(TcpListener, SocketAddr)> {
    let listener = TcpListener::bind("127.0.0.1:0").ok();
    let address = listener.as_ref().map(TcpListener::local_addr);
    listener.zip(address.and_then(Result::ok))
}

/// `stream` encrypted as `config` says.
pub(crate) fn encrypted(
    config: Arc<ServerConfig>,
    stream: TcpStream,
) -> io::Result<StreamOwned<ServerConnection, TcpStream>> {
    let session = ServerConnection::new(config).map_err(io::Error::other);
    session.map(|session| StreamOwned::new(session, stream))
}

/// How a server encrypts that proves its name with `pair`.
pub(crate) fn encryption(pair: &CertificatePair) -> Option<Arc<ServerConfig>> {
    let chain = CertificateDer::pem_slice_iter(pair.chain().as_bytes());
    let chain = chain.filter_map(Result::ok).collect();
    let key = PrivateKeyDer::from_pem_slice(pair.key().expose()).ok();
    let builder = ServerConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions();
    let config = builder.ok().zip(key).map(|(builder, key)| {
        let builder = builder.with_no_client_auth();
        builder.with_single_cert(chain, key)
    });
    config.and_then(Result::ok).map(Arc::new)
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming().filter_map(Result::ok) {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let _ = stream.set_read_timeout(Some(PATIENCE));
        lock(&shared.connections).extend(stream.try_clone());
        let ending = stream.try_clone();
        let shared = Arc::clone(shared);
        // The thread ends when the connection does.
        thread::spawn(move || {
            // Whoever calls may leave at any time.
            let _ = match shared.encryption.clone() {
                Some(config) => {
                    encrypted(config, stream).and_then(|stream| answer(stream, &shared))
                }
                None => answer(stream, &shared),
            };
            // The end reaches the caller although the service still has the connection.
            let _ = ending.and_then(|stream| stream.shutdown(Shutdown::Write));
        });
    }
}

/// What the next call gets.
fn next(shared: &Shared) -> Answering {
    let mut answers = lock(&shared.answers);
    if answers.len() > 1 {
        answers.remove(0)
    } else {
        answers.first().cloned().unwrap_or(Answering::Silent)
    }
}

/// Takes one call from `stream`, and answers it.
fn answer(stream: impl Read + Write, shared: &Shared) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let received = receive(&mut stream)?;
    let answering = next(shared);
    let echo = echo(&received);
    lock(&shared.received).push(received);
    let answering = if matches!(answering, Answering::Echo) {
        echo
    } else {
        answering
    };
    let mut send = |bytes: &[u8]| {
        let stream = stream.get_mut();
        stream.write_all(bytes).and_then(|()| stream.flush())
    };
    match answering {
        Answering::Say(pieces, pause) => {
            for (at, piece) in pieces.iter().enumerate() {
                if at > 0 {
                    thread::sleep(pause);
                }
                send(piece)?;
            }
            Ok(())
        }
        Answering::Endless(first, more) => {
            let mut going = send(&first);
            while going.is_ok() {
                going = send(&more);
            }
            going
        }
        // Until the other side ends it.
        Answering::Silent | Answering::Echo => stream.read(&mut [0]).map(drop),
    }
}

/// The answer that has the call.
fn echo(received: &Received) -> Answering {
    let line = received.line.strip_suffix(" HTTP/1.1").unwrap_or_default();
    let content = [line.as_bytes(), b"\n", &received.message].concat();
    Answering::with("200 OK", "", &content)
}

fn receive(stream: &mut impl BufRead) -> io::Result<Received> {
    let mut lines = Vec::new();
    for line in stream.by_ref().lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        lines.push(line);
    }
    let mut lines = lines.into_iter();
    let line = lines.next().unwrap_or_default();
    let headers: Vec<(String, String)> = lines
        .filter_map(|line| {
            let named = line.split_once(": ");
            named.map(|(name, value)| (name.to_lowercase(), value.to_owned()))
        })
        .collect();
    let length = headers.iter().find(|(name, _)| name == "content-length");
    let length = length.and_then(|(_, length)| length.parse().ok());
    let mut message = vec![0; length.unwrap_or(0)];
    let read = stream.read_exact(&mut message);
    read.map(|()| Received {
        line,
        headers,
        message,
    })
}
