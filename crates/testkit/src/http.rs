//! An HTTP/1.1 client for the tests of a server: it sends exactly what a test gives it, also what
//! no real client would, and reads answers as they are.

use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, KeyLog, StreamOwned};
use tokio::net::TcpSocket;

/// How long to wait for a server before a test fails.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

/// An answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    /// Its status.
    pub status: u16,
    /// Its headers in order, their names in lowercase.
    pub headers: Vec<(String, String)>,
    /// Its body.
    pub body: Vec<u8>,
}

impl Reply {
    /// The value of the first header `name`, in lowercase.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, value)| value.as_str())
    }

    /// Its body as text.
    #[must_use]
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// What a connection is made of.
#[derive(Debug)]
enum Wire {
    Plain(TcpStream),
    Encrypted(Box<StreamOwned<ClientConnection, TcpStream>>),
}

impl Read for Wire {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.read(buffer),
            Self::Encrypted(stream) => stream.read(buffer),
        }
    }
}

impl Write for Wire {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(stream) => stream.write(bytes),
            Self::Encrypted(stream) => stream.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(stream) => stream.flush(),
            Self::Encrypted(stream) => stream.flush(),
        }
    }
}

/// What a client says first over a connection, by which others on the way recognise it: its address may be changed
/// between the two ends, and this is not. Over TLS it is the random number of the client, which is not encrypted, and
/// otherwise what it sends first.
#[derive(Clone, Debug, Default)]
pub struct Beginning(Arc<OnceLock<Vec<u8>>>);

impl Beginning {
    /// Its bytes, none before the client has said anything.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        self.0.get().map_or(&[], Vec::as_slice)
    }

    /// Keeps `bytes`, if they are the first.
    fn says(&self, bytes: &[u8]) {
        self.0.get_or_init(|| bytes.to_vec());
    }

    /// `config` for the one connection whose beginning this is.
    pub(crate) fn of(&self, config: &ClientConfig) -> Arc<ClientConfig> {
        let mut config = config.clone();
        config.key_log = Arc::new(self.clone());
        Arc::new(config)
    }
}

/// The number is told with each secret, of which none is kept.
impl KeyLog for Beginning {
    fn log(&self, _: &str, random: &[u8], _: &[u8]) {
        self.says(random);
    }
}

/// One open connection.
#[derive(Debug)]
pub struct Connection(BufReader<Wire>, Beginning);

impl Connection {
    /// Connects to a server over TLS, as `config` says, and asks for `name`.
    ///
    /// # Errors
    ///
    /// The system's error, or why there was no agreement.
    pub fn encrypted(
        address: SocketAddr,
        name: &str,
        config: &Arc<ClientConfig>,
    ) -> io::Result<Self> {
        let beginning = Beginning::default();
        ServerName::try_from(name.to_owned())
            .map_err(io::Error::other)
            .and_then(|name| {
                ClientConnection::new(beginning.of(config), name).map_err(io::Error::other)
            })
            .and_then(|mut session| {
                TcpStream::connect(address).and_then(|mut stream| {
                    let mut shaken = stream.set_read_timeout(Some(PATIENCE));
                    while shaken.is_ok() && session.is_handshaking() {
                        shaken = session.complete_io(&mut stream).map(drop);
                    }
                    shaken.map(|()| {
                        let stream = Box::new(StreamOwned::new(session, stream));
                        Self(BufReader::new(Wire::Encrypted(stream)), beginning)
                    })
                })
            })
    }

    /// What was agreed on with the server, over TLS.
    #[must_use]
    pub fn session(&self) -> Option<&ClientConnection> {
        match self.0.get_ref() {
            Wire::Encrypted(stream) => Some(&stream.conn),
            Wire::Plain(_) => None,
        }
    }

    /// What it says first, also once it has.
    #[must_use]
    pub fn beginning(&self) -> Beginning {
        self.1.clone()
    }

    /// Sends `bytes` as they are.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn send_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.1.says(bytes);
        let wire = self.0.get_mut();
        wire.write_all(bytes).and_then(|()| wire.flush())
    }

    /// Reads `length` bytes.
    ///
    /// # Errors
    ///
    /// When the connection ends first.
    pub fn bytes(&mut self, length: usize) -> io::Result<Vec<u8>> {
        let mut bytes = vec![0; length];
        self.0.read_exact(&mut bytes).map(|()| bytes)
    }

    /// Connects to a server.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn open(address: SocketAddr) -> io::Result<Self> {
        TcpStream::connect(address).and_then(|stream| {
            stream
                .set_read_timeout(Some(PATIENCE))
                .map(|()| Self(BufReader::new(Wire::Plain(stream)), Beginning::default()))
        })
    }

    /// Ends it at once, as when the network breaks: the server's next read fails instead of coming to
    /// the end.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn reset(self) -> io::Result<()> {
        let stream = match self.0.into_inner() {
            Wire::Plain(stream) => stream,
            Wire::Encrypted(stream) => stream.into_parts().1,
        };
        TcpSocket::from_std_stream(stream).set_zero_linger()
    }

    /// Sends `text` as it is.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn send(&mut self, text: &str) -> io::Result<()> {
        self.send_bytes(text.as_bytes())
    }

    /// The head of the next answer, without reading its body.
    ///
    /// # Errors
    ///
    /// When the connection ends first.
    pub fn head(&mut self) -> io::Result<Reply> {
        let mut lines = (&mut self.0)
            .lines()
            .map_while(Result::ok)
            .take_while(|line| !line.is_empty());
        let status = lines.next().and_then(|line| {
            line.split(' ')
                .nth(1)
                .and_then(|status| status.parse().ok())
        });
        let headers = lines
            .filter_map(|line| {
                line.split_once(':')
                    .map(|(name, value)| (name.to_lowercase(), value.trim().to_owned()))
            })
            .collect();
        status
            .map(|status| Reply {
                status,
                headers,
                body: Vec::new(),
            })
            .ok_or_else(|| ErrorKind::UnexpectedEof.into())
    }

    /// The next answer, its body as long as its head says.
    ///
    /// # Errors
    ///
    /// When the connection ends first.
    pub fn answer(&mut self) -> io::Result<Reply> {
        self.head()
            .and_then(|head| self.body(&head).map(|body| Reply { body, ..head }))
    }

    /// The body of the answer with `head`, as long as it says.
    ///
    /// # Errors
    ///
    /// When the connection ends first.
    pub fn body(&mut self, head: &Reply) -> io::Result<Vec<u8>> {
        let length = head
            .header("content-length")
            .and_then(|length| length.parse().ok());
        self.bytes(length.unwrap_or(0))
    }

    /// Everything until the server closes the connection.
    ///
    /// # Errors
    ///
    /// When it was cut off instead.
    pub fn rest(&mut self) -> io::Result<Vec<u8>> {
        let mut rest = Vec::new();
        self.0.read_to_end(&mut rest).map(|_| rest)
    }
}

/// The address of this machine in its network, if it has one that works: whoever connects to it is seen
/// as another machine.
#[must_use]
pub fn network_address() -> Option<IpAddr> {
    // Nothing is sent to these. They only choose a way out, of which a machine may have several.
    ["192.0.2.1:9", "224.0.0.1:9", "10.0.0.1:9", "192.168.0.1:9"]
        .into_iter()
        .filter_map(|target| {
            UdpSocket::bind("0.0.0.0:0")
                .and_then(|socket| socket.connect(target).and_then(|()| socket.local_addr()))
                .ok()
        })
        .map(|address| address.ip())
        .filter(|address| !address.is_loopback() && !address.is_unspecified())
        .find(|address| {
            TcpListener::bind((*address, 0))
                .is_ok_and(|listener| listener.local_addr().is_ok_and(answers))
        })
}

/// Whether this machine can connect to `address`, one of its own.
fn answers(address: SocketAddr) -> bool {
    TcpStream::connect_timeout(&address, Duration::from_secs(2)).is_ok()
}

/// What a server at `address` answers to one request of `method` for `target`, with `headers`, each
/// a line without its end, on a connection of its own.
///
/// # Errors
///
/// When the server cannot be reached or does not answer.
pub fn ask(address: SocketAddr, method: &str, target: &str, headers: &[&str]) -> io::Result<Reply> {
    let headers: String = headers.iter().flat_map(|line| [line, "\r\n"]).collect();
    let request = format!(
        "{method} {target} HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n{headers}\r\n"
    );
    Connection::open(address).and_then(|mut connection| {
        connection.send(&request).and_then(|()| match method {
            "HEAD" => connection.head(),
            _ => connection.answer(),
        })
    })
}

/// What a server at `address` answers to a `GET` of `target`.
///
/// # Errors
///
/// As [`ask`].
pub fn get(address: SocketAddr, target: &str) -> io::Result<Reply> {
    ask(address, "GET", target, &[])
}
