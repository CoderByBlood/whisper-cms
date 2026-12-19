//! A plain HTTP client for the tests of a server: it sends exactly what a test gives it, also what
//! no real client would, and reads answers as they are.

use std::io::{self, BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// How long to wait for a server before a test fails.
const PATIENCE: Duration = Duration::from_secs(30);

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

/// One open connection.
#[derive(Debug)]
pub struct Connection(BufReader<TcpStream>);

impl Connection {
    /// Connects to a server.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn open(address: SocketAddr) -> io::Result<Self> {
        TcpStream::connect(address).and_then(|stream| {
            stream
                .set_read_timeout(Some(PATIENCE))
                .map(|()| Self(BufReader::new(stream)))
        })
    }

    /// Sends `text` as it is.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn send(&mut self, text: &str) -> io::Result<()> {
        self.0.get_mut().write_all(text.as_bytes())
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
        let mut body = vec![0; length.unwrap_or(0)];
        self.0.read_exact(&mut body).map(|()| body)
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
