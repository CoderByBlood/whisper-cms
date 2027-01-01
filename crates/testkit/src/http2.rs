//! Two HTTP/2 clients for the tests of a server: [`Http2`] asks as a browser does, and [`Frames`] sends
//! exactly what a test gives it, also what no browser would.

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use h2::client::{Builder as Client, ResponseFuture, SendRequest};
use hyper::body::Bytes;
use hyper::{Request, Response};
use rustls::ClientConfig;
use rustls::pki_types::ServerName;
use tokio::net::TcpStream;
use tokio::runtime::{Builder, Runtime};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

use crate::http::{Connection, PATIENCE, Reply};

/// A connection of HTTP/2, over TLS.
#[derive(Debug)]
pub struct Http2 {
    runtime: Runtime,
    sender: SendRequest<Bytes>,
    local: SocketAddr,
}

/// How many bytes a client takes before the server must wait to hear that it read some.
#[derive(Clone, Copy, Debug)]
pub struct Windows {
    /// Of one answer.
    pub answer: u32,
    /// Of all answers of the connection together.
    pub connection: u32,
}

impl Windows {
    /// Those of a client that says nothing about it (RFC 9113, section 6.9.2).
    pub const DEFAULT: Self = Self {
        answer: 65_535,
        connection: 65_535,
    };

    /// Those of Chromium (`net/http/http_network_session.cc`); Firefox takes 12 MB
    /// (`network.http.http2.pull-allowance`).
    pub const BROWSER: Self = Self {
        answer: 6 << 20,
        connection: 15 << 20,
    };
}

/// A request whose answer was not read yet. Dropped, it is cancelled.
#[derive(Debug)]
pub struct Pending(ResponseFuture);

impl Http2 {
    /// Connects to the server at `address`, as `config` says, asks for `name`, and takes as much at once
    /// as `windows` says.
    ///
    /// # Errors
    ///
    /// The system's error, or why there was no agreement.
    pub fn open(
        address: SocketAddr,
        name: &str,
        config: &Arc<ClientConfig>,
        windows: Windows,
    ) -> io::Result<Self> {
        let name = ServerName::try_from(name.to_owned()).map_err(io::Error::other);
        let runtime = Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build();
        let connector = TlsConnector::from(Arc::clone(config));
        name.and_then(|name| runtime.map(|runtime| (name, runtime)))
            .and_then(|(name, runtime)| {
                let sender = runtime.block_on(async {
                    let stream = TcpStream::connect(address).await?;
                    // As browsers do: otherwise a request may wait for the server to confirm what was
                    // sent before it, 40 milliseconds on Linux.
                    let _ = stream.set_nodelay(true);
                    let local = stream.local_addr();
                    let stream = connector.connect(name, stream).await?;
                    let agreed = Client::new()
                        .initial_window_size(windows.answer)
                        .initial_connection_window_size(windows.connection)
                        .handshake(stream)
                        .await
                        .map_err(io::Error::other);
                    agreed.and_then(|(sender, connection)| {
                        tokio::spawn(connection);
                        local.map(|local| (sender, local))
                    })
                });
                sender.map(|(sender, local)| Self {
                    runtime,
                    sender,
                    local,
                })
            })
    }

    /// Its own end, as the server sees it when nothing between them changes it.
    #[must_use]
    pub const fn local(&self) -> SocketAddr {
        self.local
    }

    /// Sends a request of `method` for the whole address `address`, with `headers`, and with a `body`
    /// if there is one.
    ///
    /// # Errors
    ///
    /// When the connection is closed, or the request cannot be written.
    pub fn send(
        &self,
        method: &str,
        address: &str,
        headers: &[(&str, &str)],
        body: Option<&[u8]>,
    ) -> io::Result<Pending> {
        let request = headers
            .iter()
            .fold(
                Request::builder().method(method).uri(address),
                |request, (name, value)| request.header(*name, *value),
            )
            .body(())
            .map_err(io::Error::other)?;
        let sender = self.sender.clone();
        self.runtime.block_on(async {
            let ready = timeout(PATIENCE, sender.ready()).await;
            let ready = ready.map_err(io::Error::from);
            let mut sender = ready.and_then(|ready| ready.map_err(io::Error::other))?;
            let body = body.map(Bytes::copy_from_slice);
            sender
                .send_request(request, body.is_none())
                .map(|(answer, mut sending)| {
                    // A server may answer before the body is sent, and then wants no more of it.
                    let _ = body.map(|body| sending.send_data(body, true));
                    Pending(answer)
                })
                .map_err(io::Error::other)
        })
    }

    /// Waits for the answer to `pending`.
    ///
    /// # Errors
    ///
    /// When the connection or the request ends first.
    pub fn answer(&self, pending: Pending) -> io::Result<Reply> {
        self.runtime.block_on(async {
            let read = timeout(PATIENCE, read(pending.0)).await;
            read.map_err(io::Error::from)
                .and_then(|read| read.map_err(io::Error::other))
        })
    }

    /// Waits for the answers to all `pending`, in their order, while reading them together, as a browser
    /// does.
    pub fn answers(&self, pending: Vec<Pending>) -> Vec<io::Result<Reply>> {
        self.runtime.block_on(async {
            let reading: Vec<_> = pending
                .into_iter()
                .map(|pending| tokio::spawn(timeout(PATIENCE, read(pending.0))))
                .collect();
            let mut answers = Vec::new();
            for answer in reading {
                answers.push(
                    answer
                        .await
                        .map_err(io::Error::other)
                        .and_then(|answer| answer.map_err(io::Error::from))
                        .and_then(|answer| answer.map_err(io::Error::other)),
                );
            }
            answers
        })
    }

    /// The answer to one request without a body.
    ///
    /// # Errors
    ///
    /// As [`send`](Self::send) and [`answer`](Self::answer).
    pub fn ask(&self, method: &str, address: &str, headers: &[(&str, &str)]) -> io::Result<Reply> {
        self.send(method, address, headers, None)
            .and_then(|pending| self.answer(pending))
    }
}

/// Reads an answer and its body.
async fn read(answer: ResponseFuture) -> Result<Reply, h2::Error> {
    let (head, mut body) = answer.await.map(Response::into_parts)?;
    let headers = head
        .headers
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes());
            (name.as_str().to_owned(), value.into_owned())
        })
        .collect();
    let mut bytes = Ok(Vec::new());
    while bytes.is_ok()
        && let Some(piece) = body.data().await
    {
        bytes = bytes.and_then(|mut bytes: Vec<u8>| {
            piece.map(|piece| {
                let _ = body.flow_control().release_capacity(piece.len());
                bytes.extend_from_slice(&piece);
                bytes
            })
        });
    }
    bytes.map(|body| Reply {
        status: head.status.as_u16(),
        headers,
        body,
    })
}

/// The kinds of frames (RFC 9113, section 6).
pub mod kind {
    /// A part of a body.
    pub const DATA: u8 = 0;
    /// The head of a request or an answer.
    pub const HEADERS: u8 = 1;
    /// How much a request matters.
    pub const PRIORITY: u8 = 2;
    /// The end of a request before its answer.
    pub const RST_STREAM: u8 = 3;
    /// What one side tells the other about itself.
    pub const SETTINGS: u8 = 4;
    /// A question whether the other side is there.
    pub const PING: u8 = 6;
    /// The end of a connection.
    pub const GOAWAY: u8 = 7;
    /// How much more may be sent.
    pub const WINDOW_UPDATE: u8 = 8;
    /// More of a head.
    pub const CONTINUATION: u8 = 9;
}

/// One frame as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Its kind.
    pub kind: u8,
    /// Its flags.
    pub flags: u8,
    /// The request it belongs to; 0 for the connection.
    pub stream: u32,
    /// What it holds.
    pub content: Vec<u8>,
}

/// A connection of HTTP/2 that sends any frame.
#[derive(Debug)]
pub struct Frames(Connection);

impl Frames {
    /// Connects to the server at `address`, as `config` says, asks for `name`, and sends what every
    /// client begins with, and `settings` of it, each a number and its value.
    ///
    /// # Errors
    ///
    /// The system's error, or why there was no agreement.
    pub fn open(
        address: SocketAddr,
        name: &str,
        config: &Arc<ClientConfig>,
        settings: &[(u16, u32)],
    ) -> io::Result<Self> {
        let content: Vec<u8> = settings
            .iter()
            .flat_map(|(number, value)| number.to_be_bytes().into_iter().chain(value.to_be_bytes()))
            .collect();
        Connection::encrypted(address, name, config).and_then(|mut connection| {
            connection
                .send("PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n")
                .map(|()| Self(connection))
                .and_then(|mut frames| frames.send(kind::SETTINGS, 0, 0, &content).map(|()| frames))
        })
    }

    /// Ends the connection as [`Connection::reset`] does.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn reset(self) -> io::Result<()> {
        self.0.reset()
    }

    /// Sends one frame, or only its head if `content` is longer than a frame can say.
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn send(&mut self, kind: u8, flags: u8, stream: u32, content: &[u8]) -> io::Result<()> {
        self.send_all(&frame(kind, flags, stream, content))
    }

    /// Sends frames made by [`frame`].
    ///
    /// # Errors
    ///
    /// The system's error.
    pub fn send_all(&mut self, frames: &[u8]) -> io::Result<()> {
        self.0.send_bytes(frames)
    }

    /// Reads the next frame.
    ///
    /// # Errors
    ///
    /// When the connection ends first.
    pub fn read(&mut self) -> io::Result<Frame> {
        self.0.bytes(9).and_then(|head| {
            let number = |from: usize, to: usize| {
                head.iter()
                    .take(to)
                    .skip(from)
                    .fold(0_u32, |sum, byte| (sum << 8) | u32::from(*byte))
            };
            let byte = |at: usize| head.get(at).copied().unwrap_or_default();
            let (kind, flags) = (byte(3), byte(4));
            let stream = number(5, 9) & 0x7fff_ffff;
            self.0.bytes(number(0, 3) as usize).map(|content| Frame {
                kind,
                flags,
                stream,
                content,
            })
        })
    }

    /// Reads every frame until the server closes the connection.
    ///
    /// # Errors
    ///
    /// When the server does not close it in time.
    pub fn rest(&mut self) -> io::Result<Vec<Frame>> {
        let mut frames = Vec::new();
        loop {
            match self.read() {
                Ok(frame) => frames.push(frame),
                Err(error) => {
                    let late = matches!(
                        error.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                    );
                    return (!late).then_some(frames).ok_or(error);
                }
            }
        }
    }
}

/// The bytes of one frame.
#[must_use]
pub fn frame(kind: u8, flags: u8, stream: u32, content: &[u8]) -> Vec<u8> {
    let length = u32::try_from(content.len())
        .unwrap_or(u32::MAX)
        .to_be_bytes();
    length
        .into_iter()
        .skip(1)
        .chain([kind, flags])
        .chain(stream.to_be_bytes())
        .chain(content.iter().copied())
        .collect()
}

/// `headers` as the content of a frame, each written out in full (RFC 7541, section 6.2.2).
#[must_use]
pub fn head(headers: &[(&str, &str)]) -> Vec<u8> {
    let text = |text: &str| {
        // A length below 127 is one byte; a longer one has the rest in groups of 7 bits.
        let mut length = Vec::new();
        let mut rest = text.len();
        if rest < 127 {
            length.extend(u8::try_from(rest));
        } else {
            length.push(127);
            rest -= 127;
            while rest >= 128 {
                length.extend(u8::try_from(rest % 128 + 128));
                rest /= 128;
            }
            length.extend(u8::try_from(rest));
        }
        length.extend_from_slice(text.as_bytes());
        length
    };
    headers
        .iter()
        .flat_map(|(name, value)| {
            let mut field = vec![0];
            field.extend(text(name));
            field.extend(text(value));
            field
        })
        .collect()
}

/// The status in the head of an answer, if it is one of those with a number of their own in HPACK: 200,
/// 204, 206, 304, 400, 404, and 500.
#[must_use]
pub fn status(head: &[u8]) -> Option<u16> {
    let known = [200, 204, 206, 304, 400, 404, 500];
    // A head may begin with a change of the table's size.
    head.iter()
        .find(|byte| **byte & 0xe0 != 0x20)
        .and_then(|byte| byte.checked_sub(0x88))
        .and_then(|index| known.get(usize::from(index)).copied())
}
