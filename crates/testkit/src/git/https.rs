//! A loopback HTTPS server for Git's smart-HTTP protocol, backed by `git http-backend`.
//!
//! Each connection is served on its own thread: a TLS handshake with a throwaway certificate
//! authority, one HTTP/1.1 request, an optional Basic-authentication check, and one run of the
//! CGI program, whose answer is returned with `Connection: close`.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::iter;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

use super::Git;

/// The user name clients send with a token (research R4).
pub const TOKEN_USER: &str = "x-access-token";

/// How the requests the server saw were authenticated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Requests {
    /// With the expected credentials.
    pub authenticated: usize,
    /// Without credentials.
    pub anonymous: usize,
    /// With other credentials, which were refused.
    pub refused: usize,
}

/// How a server answers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pace {
    /// At once.
    #[default]
    Whole,
    /// Not at all, while the connection stays open.
    Silent,
    /// With half of what a fetch asked for, and then nothing.
    Halting,
    /// With what a fetch asked for, a byte at a time.
    Slow,
    /// With progress before what a fetch asked for, without end.
    Endless,
}

/// What every connection's thread shares.
#[derive(Debug)]
struct Context {
    pace: Mutex<Pace>,
    stop: AtomicBool,
    git: Git,
    root: PathBuf,
    expected: Option<String>,
    requests: Mutex<Requests>,
    /// The fetches that it began to answer.
    fetches: AtomicUsize,
}

/// A running server. It stops when dropped.
#[derive(Debug)]
pub struct HttpsServer {
    address: SocketAddr,
    authority: String,
    context: Arc<Context>,
    accepting: Option<JoinHandle<()>>,
}

impl HttpsServer {
    /// Starts serving the repositories under `root` on a loopback port, with `git` running the
    /// backend. When `token` is given, every request must carry it as the password of user
    /// [`TOKEN_USER`]; otherwise anyone may read.
    ///
    /// Returns `None` when the certificates, the TLS settings, or the port cannot be set up.
    #[must_use]
    pub fn start(git: &Git, root: &Path, token: Option<&str>) -> Option<Self> {
        certificates()
            .zip(TcpListener::bind("127.0.0.1:0").ok())
            .and_then(|((authority, config), listener)| {
                listener.local_addr().ok().map(|address| {
                    let context = Arc::new(Context {
                        pace: Mutex::default(),
                        stop: AtomicBool::new(false),
                        git: git.clone(),
                        root: root.to_path_buf(),
                        expected: token.map(|token| basic(&format!("{TOKEN_USER}:{token}"))),
                        requests: Mutex::new(Requests::default()),
                        fetches: AtomicUsize::new(0),
                    });
                    let accepting = {
                        let context = Arc::clone(&context);
                        thread::spawn(move || accept(&listener, &config, &context))
                    };
                    Self {
                        address,
                        authority,
                        context,
                        accepting: Some(accepting),
                    }
                })
            })
    }

    /// The address of the repository `name` under the root, such as
    /// `https://127.0.0.1:52341/site.git`.
    #[must_use]
    pub fn url(&self, name: &str) -> String {
        format!("https://{}/{name}", self.address)
    }

    /// The certificate authority's certificate, in PEM, for clients to trust.
    #[must_use]
    pub fn authority(&self) -> &str {
        &self.authority
    }

    /// Answers in this way from the next request on.
    pub fn answer(&self, pace: Pace) {
        *self
            .context
            .pace
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = pace;
    }

    /// How many requests for what a fetch wants it began to answer so far. A client with little patience may leave
    /// before that.
    #[must_use]
    pub fn fetches(&self) -> usize {
        self.context.fetches.load(Ordering::SeqCst)
    }

    /// How the requests so far were authenticated.
    #[must_use]
    pub fn requests(&self) -> Requests {
        *self
            .context
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for HttpsServer {
    fn drop(&mut self) {
        self.context.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.address);
        let _ = self.accepting.take().map(JoinHandle::join);
    }
}

/// A throwaway certificate authority, in PEM, and TLS settings with a certificate it signed for
/// `localhost` and `127.0.0.1`.
fn certificates() -> Option<(String, Arc<ServerConfig>)> {
    let mut authority = CertificateParams::default();
    authority.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    authority
        .distinguished_name
        .push(DnType::CommonName, "WhisperCMS test authority");
    KeyPair::generate()
        .ok()
        .and_then(|key| {
            authority
                .self_signed(&key)
                .ok()
                .map(|certificate| (certificate.pem(), Issuer::new(authority, key)))
        })
        .and_then(|(pem, issuer)| {
            KeyPair::generate()
                .ok()
                .zip(
                    CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
                        .ok(),
                )
                .and_then(|(key, mut params)| {
                    params
                        .distinguished_name
                        .push(DnType::CommonName, "localhost");
                    params
                        .signed_by(&key, &issuer)
                        .ok()
                        .map(|certificate| (certificate, key))
                })
                .and_then(|(certificate, key)| {
                    ServerConfig::builder_with_provider(Arc::new(
                        rustls::crypto::aws_lc_rs::default_provider(),
                    ))
                    .with_safe_default_protocol_versions()
                    .ok()
                    .and_then(|builder| {
                        builder
                            .with_no_client_auth()
                            .with_single_cert(
                                vec![certificate.der().clone()],
                                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
                            )
                            .ok()
                    })
                })
                .map(|config| (pem, Arc::new(config)))
        })
}

/// Accepts connections until `stop` is set, serving each on its own thread.
fn accept(listener: &TcpListener, config: &Arc<ServerConfig>, context: &Arc<Context>) {
    for stream in listener.incoming().flatten() {
        if context.stop.load(Ordering::SeqCst) {
            break;
        }
        let (config, context) = (Arc::clone(config), Arc::clone(context));
        thread::spawn(move || serve(stream, config, &context));
    }
}

/// Serves one request on `stream`; a failed handshake ends it.
fn serve(stream: TcpStream, config: Arc<ServerConfig>, context: &Context) {
    let _ = ServerConnection::new(config).map(|connection| {
        let mut tls = StreamOwned::new(connection, stream);
        let request = read_request(&mut BufReader::new(&mut tls));
        let response = respond(context, &request);
        let _ = send(&mut tls, context, &request, &response);
        tls.conn.send_close_notify();
        let _ = tls.flush();
    });
}

/// Sends the `response` to `request` at the pace of `context`.
fn send(
    to: &mut impl Write,
    context: &Context,
    request: &Request,
    response: &[u8],
) -> io::Result<()> {
    const PACK: &[u8] = b"000dpackfile\n";
    // Until the server is dropped.
    let wait = |time| {
        thread::sleep(time);
        !context.stop.load(Ordering::SeqCst)
    };
    let short = Duration::from_millis(10);
    let fetches = request
        .body
        .windows(13)
        .any(|part| part == b"command=fetch");
    (context.fetches).fetch_add(usize::from(fetches), Ordering::SeqCst);
    let pace = *context.pace.lock().unwrap_or_else(PoisonError::into_inner);
    match pace {
        Pace::Silent => {
            while wait(short) {}
            Ok(())
        }
        Pace::Halting if fetches => {
            let (half, _) = response.split_at(response.len() / 2);
            let sent = to.write_all(half).and_then(|()| to.flush());
            while sent.is_ok() && wait(short) {}
            sent
        }
        Pace::Slow if fetches => response.chunks(1).try_for_each(|byte| {
            let sent = to.write_all(byte).and_then(|()| to.flush());
            sent.and(
                wait(short)
                    .then_some(())
                    .ok_or(io::Error::from(io::ErrorKind::Interrupted)),
            )
        }),
        Pace::Endless if fetches => {
            let at = response.windows(PACK.len()).position(|part| part == PACK);
            let (before, _) = response.split_at(at.unwrap_or_default());
            // It says how long it is.
            let before = String::from_utf8_lossy(before).replace("Content-Length", "X-Length");
            let mut sent = to.write_all(&[before.as_bytes(), PACK].concat());
            while sent.is_ok() && wait(short) {
                sent = to.write_all(b"0009\x02abc\n").and_then(|()| to.flush());
            }
            sent
        }
        _ => to.write_all(response).and_then(|()| to.flush()),
    }
}

/// One HTTP request.
#[derive(Debug)]
struct Request {
    method: String,
    path: String,
    query: String,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
}

/// Reads one request: its line, its headers, and a body of `Content-Length` bytes. What is
/// missing or malformed is read as empty, for the backend to refuse.
fn read_request(reader: &mut impl BufRead) -> Request {
    let line = read_line(reader);
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or_default().to_owned();
    let target = parts.next().unwrap_or_default();
    let headers: BTreeMap<String, String> =
        iter::from_fn(|| Some(read_line(reader)).filter(|header| !header.is_empty()))
            .filter_map(|header| {
                header.split_once(':').map(|(name, value)| {
                    (name.trim().to_ascii_lowercase(), value.trim().to_owned())
                })
            })
            .collect();
    let length = headers
        .get("content-length")
        .and_then(|length| length.parse().ok())
        .unwrap_or(0);
    let mut body = Vec::new();
    let _ = reader.take(length).read_to_end(&mut body);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    Request {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        body,
    }
}

/// One line without its line ending; empty at the end of the stream.
fn read_line(reader: &mut impl BufRead) -> String {
    let mut line = String::new();
    let _ = reader.read_line(&mut line);
    line.trim_end_matches(['\r', '\n']).to_owned()
}

/// The response to `request`: 401 when the credentials are missing or wrong, else what the
/// backend answers.
fn respond(context: &Context, request: &Request) -> Vec<u8> {
    let given = request.headers.get("authorization");
    let outcome = match (&context.expected, given) {
        (Some(expected), Some(given)) if given == expected => Ok(()),
        (Some(_), Some(_)) => Err(true),
        (Some(_), None) => Err(false),
        (None, _) => Ok(()),
    };
    {
        let mut requests = context
            .requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match (outcome, given) {
            (Ok(()), Some(_)) => requests.authenticated += 1,
            (Ok(()) | Err(false), None) => requests.anonymous += 1,
            (Err(_), _) => requests.refused += 1,
        }
    }
    match outcome {
        Ok(()) => backend(context, request),
        Err(_) => [
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\n".as_slice(),
            b"Content-Length: 0\r\nConnection: close\r\n\r\n",
        ]
        .concat(),
    }
}

/// Runs `git http-backend` for `request` and turns its CGI answer into an HTTP response.
fn backend(context: &Context, request: &Request) -> Vec<u8> {
    let header = |name: &str| request.headers.get(name).cloned().unwrap_or_default();
    let mut command = context.git.command(&context.root);
    command
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", &context.root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &request.method)
        .env("PATH_INFO", &request.path)
        .env("QUERY_STRING", &request.query)
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", request.body.len().to_string())
        .env("HTTP_GIT_PROTOCOL", header("git-protocol"))
        .env("HTTP_CONTENT_ENCODING", header("content-encoding"))
        .env("REMOTE_ADDR", "127.0.0.1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    command
        .spawn()
        .ok()
        .and_then(|mut child| {
            let written = child
                .stdin
                .take()
                .is_some_and(|mut stdin| stdin.write_all(&request.body).is_ok());
            child
                .wait_with_output()
                .ok()
                .filter(|_| written)
                .map(|output| cgi_response(&output.stdout))
        })
        .unwrap_or(plain("500 Internal Server Error", "the backend failed"))
}

/// An HTTP response from a CGI program's output, whose headers end with an empty line as Git
/// writes them (`\r\n`): its `Status` header, if any, its other headers, and its body.
fn cgi_response(output: &[u8]) -> Vec<u8> {
    let split = output
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map_or((output.len(), 0), |at| (at, 4));
    let (head, body) = output.split_at(split.0);
    let body = body.get(split.1..).unwrap_or_default();
    let head = String::from_utf8_lossy(head);
    let mut status = "200 OK".to_owned();
    let mut headers = String::new();
    for line in head.lines().filter(|line| !line.is_empty()) {
        if let Some(value) = line.strip_prefix("Status:") {
            value.trim().clone_into(&mut status);
        } else {
            headers.push_str(line);
            headers.push_str("\r\n");
        }
    }
    [
        format!(
            "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .as_bytes(),
        body,
    ]
    .concat()
}

/// A plain-text response.
fn plain(status: &str, text: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: \
         close\r\n\r\n{text}",
        text.len()
    )
    .into_bytes()
}

/// The `Authorization` value for Basic authentication with `credentials` (`user:password`).
fn basic(credentials: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let encoded: String = credentials
        .as_bytes()
        .chunks(3)
        .flat_map(|chunk| {
            let [high, middle, low] =
                [0, 1, 2].map(|i| u32::from(chunk.get(i).copied().unwrap_or(0)));
            let value = high << 16 | middle << 8 | low;
            (0..4).map(move |i| {
                if i <= chunk.len() {
                    let index = usize::try_from(value >> (18 - 6 * i) & 0x3f).unwrap_or(0);
                    char::from(ALPHABET.get(index).copied().unwrap_or(b'='))
                } else {
                    '='
                }
            })
        })
        .collect();
    format!("Basic {encoded}")
}
