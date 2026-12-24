//! A proxy for tests: it opens tunnels on a loopback port, as a company's does for its servers, and keeps
//! what it is asked and what it sees of what goes through. It can ask for a password, refuse, be silent, and
//! lead a name elsewhere.

use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use base64ct::{Base64, Encoding};
use domain::certificate::CertificatePair;
use rustls::ServerConfig;

use crate::service::{encrypted, encryption, listen, lock};

/// How long a proxy waits for its caller to say something.
const PATIENCE: Duration = Duration::from_secs(20);

/// How long a tunnel rests when neither side says anything.
const REST: Duration = Duration::from_millis(2);

/// What a proxy does when it is asked for a tunnel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Proxying {
    /// Opens it.
    Tunnel,
    /// Refuses with a status, such as `403 Forbidden`.
    Refuse(&'static str),
    /// Says nothing.
    Silent,
}

/// What the threads of a proxy share.
#[derive(Debug)]
struct Shared {
    encryption: Option<Arc<ServerConfig>>,
    doing: Mutex<Proxying>,
    /// What `Proxy-Authorization` has to be.
    password: Mutex<Option<String>>,
    /// Where names lead, with their ports. All others lead to this machine.
    leads: Mutex<HashMap<String, SocketAddr>>,
    asked: Mutex<Vec<String>>,
    seen: Mutex<Vec<u8>>,
    connections: Mutex<Vec<TcpStream>>,
    stop: AtomicBool,
}

/// A running proxy, which ends when it is dropped.
#[derive(Debug)]
pub struct TestProxy {
    address: SocketAddr,
    shared: Arc<Shared>,
    accepting: Option<JoinHandle<()>>,
}

impl TestProxy {
    /// A proxy that opens every tunnel. It is itself reached encrypted if there is a `pair`. `None` when the
    /// system gives no port.
    #[must_use]
    pub fn start(pair: Option<&CertificatePair>) -> Option<Self> {
        let encryption = pair.map_or(Some(None), |pair| encryption(pair).map(Some));
        let (encryption, (listener, address)) = encryption.zip(listen())?;
        let shared = Arc::new(Shared {
            encryption,
            doing: Mutex::new(Proxying::Tunnel),
            password: Mutex::default(),
            leads: Mutex::default(),
            asked: Mutex::default(),
            seen: Mutex::default(),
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

    /// Makes it do `doing` from now on.
    pub fn change(&self, doing: Proxying) {
        *lock(&self.shared.doing) = doing;
    }

    /// Makes it ask for `user` and `password`.
    pub fn ask_for(&self, user: &str, password: &str) {
        let expected = Base64::encode_string(format!("{user}:{password}").as_bytes());
        *lock(&self.shared.password) = Some(format!("Basic {expected}"));
    }

    /// Makes it lead `host`, with its port, to `address`.
    pub fn lead(&self, host: &str, address: SocketAddr) {
        lock(&self.shared.leads).insert(host.to_owned(), address);
    }

    /// The hosts with their ports to which it was asked for a tunnel, in order.
    #[must_use]
    pub fn asked(&self) -> Vec<String> {
        lock(&self.shared.asked).clone()
    }

    /// Everything that went through its tunnels, in both directions, as it saw it.
    #[must_use]
    pub fn seen(&self) -> Vec<u8> {
        lock(&self.shared.seen).clone()
    }
}

impl Drop for TestProxy {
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

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    for stream in listener.incoming().filter_map(Result::ok) {
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        let shared = Arc::clone(shared);
        // The thread ends when the connection does.
        thread::spawn(move || {
            // Whoever asks may leave at any time.
            let _ = stream.try_clone().and_then(|plain| {
                let _ = plain.set_read_timeout(Some(PATIENCE));
                lock(&shared.connections).extend(plain.try_clone());
                let served = match shared.encryption.clone() {
                    Some(config) => {
                        encrypted(config, stream).and_then(|stream| serve(stream, &plain, &shared))
                    }
                    None => serve(stream, &plain, &shared),
                };
                // Whoever asked for what cannot be had hears of it at once.
                served.or_else(|_| plain.shutdown(Shutdown::Both))
            });
        });
    }
}

/// Takes one request from `stream`, which is `plain` below its encryption, and does what it is told to.
fn serve(stream: impl Read + Write, plain: &TcpStream, shared: &Shared) -> io::Result<()> {
    // Nobody says anything after a request before it is answered, so nothing is lost with this.
    let mut stream = BufReader::new(stream);
    let mut lines = Vec::new();
    for line in stream.by_ref().lines() {
        let line = line?;
        if line.is_empty() {
            break;
        }
        lines.push(line);
    }
    let mut stream = stream.into_inner();
    let mut words = lines.first().map_or("", String::as_str).split(' ');
    let (method, host) = (words.next(), words.next().unwrap_or_default());
    lock(&shared.asked).push(host.to_owned());
    let given = lines.iter().find_map(|line| {
        let (name, value) = line.split_once(": ")?;
        name.eq_ignore_ascii_case("proxy-authorization")
            .then_some(value)
    });
    let password = lock(&shared.password).clone();
    let doing = *lock(&shared.doing);
    let refusal = match doing {
        Proxying::Silent => return stream.read(&mut [0]).map(drop),
        Proxying::Refuse(status) => Some(status),
        Proxying::Tunnel if password.as_deref().is_some_and(|one| Some(one) != given) => {
            Some("407 Proxy Authentication Required")
        }
        Proxying::Tunnel if method != Some("CONNECT") => Some("405 Method Not Allowed"),
        Proxying::Tunnel => None,
    };
    if let Some(status) = refusal {
        let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
        return say(&mut stream, &answer).and_then(|()| plain.shutdown(Shutdown::Write));
    }
    let port = host
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok());
    let here = SocketAddr::from(([127, 0, 0, 1], port.unwrap_or(443)));
    let to = lock(&shared.leads).get(host).copied().unwrap_or(here);
    let opened = "HTTP/1.1 200 Connection established\r\n\r\n";
    let server = TcpStream::connect(to);
    let server = server.and_then(|server| say(&mut stream, opened).map(|()| server))?;
    lock(&shared.connections).extend(server.try_clone());
    pass((&mut stream, plain), (&mut &server, &server), shared);
    let _ = server.shutdown(Shutdown::Both);
    let _ = plain.shutdown(Shutdown::Both);
    Ok(())
}

/// Says `text` at once.
fn say(stream: &mut impl Write, text: &str) -> io::Result<()> {
    let said = stream.write_all(text.as_bytes());
    said.and_then(|()| stream.flush())
}

/// Passes on what either side says until one of them ends. Each side is a stream and the connection below it.
fn pass(
    (client, below_client): (&mut (impl Read + Write), &TcpStream),
    (server, below_server): (&mut (impl Read + Write), &TcpStream),
    shared: &Shared,
) {
    let mut goes_on = true;
    while goes_on && !shared.stop.load(Ordering::SeqCst) {
        let before = lock(&shared.seen).len();
        goes_on = turn((client, below_client), server, shared)
            && turn((server, below_server), client, shared);
        if lock(&shared.seen).len() == before {
            thread::sleep(REST);
        }
    }
}

/// Passes on what `from` says now, and gives whether it may say more. A connection that breaks is one that
/// ends.
///
/// Reading does not wait, rather than for a short time: Windows can lose what arrives at the moment when such
/// a time is over, and then both sides wait for each other.
fn turn((from, below): (&mut impl Read, &TcpStream), to: &mut impl Write, shared: &Shared) -> bool {
    let mut piece = [0; 16 << 10];
    let _ = below.set_nonblocking(true);
    let read = from.read(&mut piece);
    let _ = below.set_nonblocking(false);
    match read {
        Ok(0) => false,
        Ok(length) => {
            let piece = piece.get(..length).unwrap_or_default();
            lock(&shared.seen).extend_from_slice(piece);
            to.write_all(piece).and_then(|()| to.flush()).is_ok()
        }
        Err(error) => error.kind() == ErrorKind::WouldBlock,
    }
}
