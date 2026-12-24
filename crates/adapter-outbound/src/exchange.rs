//! A call and its answer on a connection of their own, as HTTP/1.1 (contracts/services.md).

use std::error::Error;
use std::fmt::Write;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use application::extensions::outbound::Ready;
use domain::service::{CallFailure, ServiceAnswer, ServiceAnswerLimits, ServiceGrant};
use http_body_util::{BodyExt, Full};
use hyper::body::{Body, Bytes, Incoming};
use hyper::client::conn::http1::{Builder, Connection, SendRequest};
use hyper::header::{ACCEPT_ENCODING, CONNECTION, CONTENT_LENGTH, HOST, USER_AGENT};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinSet;

use crate::Attempted;

/// The most bytes of the head of an answer: what its headers may have, and what is around them.
const HEAD: usize = ServiceAnswerLimits::HEADER_BYTES + (8 << 10);

/// The message of a call, which is sent from where it is.
struct Message(Arc<Ready>);

impl AsRef<[u8]> for Message {
    fn as_ref(&self) -> &[u8] {
        self.0.call().message()
    }
}

/// What is sent.
type Sent = Request<Full<Bytes>>;

/// Begins to speak HTTP/1.1 as `builder` says over `stream`, if it was opened, to send `request`, if there is
/// one. What fails here is `broken`.
pub(crate) async fn begin<S: AsyncRead + AsyncWrite + Unpin, E: Copy>(
    builder: &Builder,
    stream: Result<S, E>,
    request: Option<Sent>,
    broken: E,
) -> Result<
    (
        SendRequest<Full<Bytes>>,
        Connection<TokioIo<S>, Full<Bytes>>,
        Sent,
    ),
    E,
> {
    let request = request.ok_or(broken);
    let (stream, request) = stream.and_then(|stream| request.map(|request| (stream, request)))?;
    let shaken = builder.handshake(TokioIo::new(stream)).await;
    let shaken = shaken.map(|(sender, connection)| (sender, connection, request));
    shaken.or(Err(broken))
}

/// Sends the call of `ready` over `stream`, if it was opened, with its key, and reads the answer within its
/// limits. `sent` becomes true when the service may have something of it.
pub(crate) async fn exchange(
    stream: Result<impl AsyncRead + AsyncWrite + Send + Unpin + 'static, CallFailure>,
    ready: Ready,
    sent: &AtomicBool,
) -> Attempted {
    let ready = Arc::new(ready);
    let mut builder = Builder::new();
    builder
        .max_headers(ServiceAnswerLimits::HEADERS)
        .max_header_size(HEAD);
    let begun = begin(&builder, stream, request(&ready), CallFailure::BrokenOff).await;
    let (mut sender, connection, request) = begun?;
    sent.store(true, Ordering::SeqCst);
    // Does the work, and ends with this, when nobody waits for the answer any more.
    let mut driving = JoinSet::new();
    driving.spawn(connection);
    let answer = sender.send_request(request).await;
    let answer = read(answer).await?;
    if ready.key().is_some_and(|key| key.is_in(&answer)) {
        return Err(CallFailure::GaveKey);
    }
    Ok(answer)
}

/// The call of `ready` as it is sent. Its parts were checked when it was taken, so there is always one.
fn request(ready: &Arc<Ready>) -> Option<Sent> {
    let call = ready.call();
    let agent = format!("WhisperCMS ({})", ready.plugin());
    let mut request = Request::builder()
        .method(call.method().as_str())
        .uri(target(call.path()))
        .header(HOST, host(ready.grant()))
        .header(CONNECTION, "close")
        .header(USER_AGENT, agent)
        // A key could not be found in an answer that is compressed.
        .header(ACCEPT_ENCODING, "identity")
        .header(CONTENT_LENGTH, call.message().len());
    for (name, value) in call.headers() {
        request = request.header(name.as_str(), value);
    }
    if let Some(key) = ready.key() {
        request = request.header(key.header(), key.value());
        let header = request.headers_mut();
        let header = header.and_then(|headers| headers.get_mut(key.header()));
        let _ = header.map(|header| header.set_sensitive(true));
    }
    let message = Bytes::from_owner(Message(Arc::clone(ready)));
    request.body(Full::new(message)).ok()
}

/// `path` as it may be sent: the characters that no address may have (RFC 3986) become `%3C` and the like,
/// as browsers do it, too. Services read both alike.
fn target(path: &str) -> String {
    let mut target = String::with_capacity(path.len());
    for one in path.chars() {
        if matches!(one, '"' | '<' | '>' | '^' | '`' | '{' | '|' | '}') {
            // Writing to a text cannot fail.
            let _ = write!(target, "%{:02X}", u32::from(one));
        } else {
            target.push(one);
        }
    }
    target
}

/// How the service of `grant` is addressed: with its port, unless it is the one that everybody assumes.
fn host(grant: &ServiceGrant) -> String {
    let host = grant.host();
    let usual = if grant.encrypted() { 443 } else { 80 };
    let port = format!(":{}", host.port());
    let name = host.as_str();
    let name = name.strip_suffix(&port).unwrap_or(name);
    if host.port() == usual {
        name.to_owned()
    } else {
        format!("{name}{port}")
    }
}

/// Reads all of `answer`, if there is one.
async fn read(answer: hyper::Result<Response<Incoming>>) -> Attempted {
    let answer = answer.map_err(|error| failure(&error))?;
    let (head, mut body) = answer.into_parts();
    let most = ServiceAnswerLimits::CONTENT;
    if body.size_hint().lower() > most as u64 {
        return Err(CallFailure::TooLarge);
    }
    let mut content = Vec::new();
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|error| failure(&error))?;
        let data = frame.into_data().unwrap_or_default();
        if content.len() + data.len() > most {
            return Err(CallFailure::TooLarge);
        }
        content.extend_from_slice(&data);
    }
    let headers = head.headers.iter();
    let headers = headers.map(|(name, value)| (name.to_string(), value.as_bytes().to_vec()));
    ServiceAnswer::new(head.status.as_u16(), headers.collect(), content)
}

/// Why there is no answer, once something of the call was sent.
fn failure(error: &hyper::Error) -> CallFailure {
    let source = error.source().and_then(|one| one.downcast_ref());
    let garbled = source.is_some_and(|source: &io::Error| {
        matches!(
            source.kind(),
            io::ErrorKind::InvalidData | io::ErrorKind::InvalidInput
        )
    });
    if error.is_parse_too_large() {
        CallFailure::TooLarge
    } else if error.is_parse() || garbled {
        CallFailure::BadAnswer
    } else {
        CallFailure::BrokenOff
    }
}
