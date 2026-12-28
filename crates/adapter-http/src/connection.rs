//! One visitor's connection: its encryption, its protocol, its limits, and how it ends.

use std::future::poll_fn;
use std::io;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use application::extensions::RequestPhases;
use application::serving::Current;
use application::telemetry::Metrics;
use hyper::Request;
use hyper::body::{Body as _, Incoming};
use hyper::server::conn::{http1, http2};
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use jiff::Timestamp;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _, ReadBuf, copy, sink};
use tokio::net::TcpStream;
use tokio::time::{Sleep, sleep, timeout};

use crate::budget::{Budget, Quiet};
use crate::respond::{Visit, connection_refused, handle, handshake_ended, unreadable};
use crate::server::{Asked, Limits, Port};
use crate::tls::{Handshake, Secured, shake};

/// The least that `hyper` can be told to keep of a request's head.
const LEAST_HEAD: usize = 8 * 1024;

/// The bytes that `h2` keeps of an answer until they can be sent.
const SEND_BUFFER: usize = 16 * 1024;

/// The bytes of a body that a visitor may send without being asked for more: bodies are not read.
const WINDOW: u32 = 64 * 1024;

/// How long what a visitor still sends is taken, and thrown away, after an answer that did not wait for it.
const LINGERING: Duration = Duration::from_secs(2);

/// Answers the requests of the connection `stream` until it is closed, or those in progress when the
/// server is `asked` to stop.
pub(crate) async fn serve<A, P, C, M>(
    stream: TcpStream,
    visit: Visit<A, P, C, M>,
    limits: Limits,
    asked: Asked,
) where
    A: Current,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    // Answers are written whole, so waiting to fill a packet only delays them.
    let _ = stream.set_nodelay(true);
    let budget = Arc::new(Budget::new(&limits));
    let stream = Progressing {
        stream,
        allowed: limits.stalled,
        stalled: None,
        budget: Arc::clone(&budget),
    };
    let Port::Encrypted {
        hosts,
        certificates,
    } = &*visit.port
    else {
        return http1(stream, visit, &limits, asked).await;
    };
    let shaken = timeout(limits.handshake, shake(stream, hosts, certificates))
        .await
        .unwrap_or(Err(Handshake::TimedOut));
    handshake_ended(&visit.site.metrics, shaken.as_ref().err().copied());
    match shaken {
        Ok(Secured {
            stream,
            http2: true,
        }) => http2(stream, visit, &limits, asked, budget).await,
        Ok(Secured { stream, .. }) => http1(stream, visit, &limits, asked).await,
        Err(_) => {}
    }
}

/// Speaks HTTP/1.1 over `stream`.
async fn http1<S, A, P, C, M>(
    stream: S,
    visit: Visit<A, P, C, M>,
    limits: &Limits,
    mut asked: Asked,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send,
    A: Current,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    let site = Arc::clone(&visit.site);
    // Whether the last request came with a message, which may not have been read.
    let message = Arc::new(AtomicBool::new(false));
    let noted = Arc::clone(&message);
    let service = service_fn(move |request: Request<Incoming>| {
        noted.store(!request.body().is_end_stream(), Ordering::Relaxed);
        Box::pin(handle(visit.clone(), None, request))
    });
    let mut connection = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(limits.head_time)
        .max_buf_size(limits.head_bytes.max(LEAST_HEAD))
        .serve_connection(TokioIo::new(stream), service);
    let ended = tokio::select! {
        ended = poll_fn(|context| connection.poll_without_shutdown(context)) => ended,
        () = asked.times(1) => {
            Pin::new(&mut connection).graceful_shutdown();
            poll_fn(|context| connection.poll_without_shutdown(context)).await
        }
    };
    let stream = connection.into_parts().io.into_inner();
    match ended {
        Ok(()) => close(stream, message.load(Ordering::Relaxed)).await,
        Err(error) => {
            closed_early(&error, &site.metrics);
            if error.is_parse() {
                close(stream, true).await;
            }
        }
    }
}

/// Ends `stream`. If something may be `unread`, takes what still comes for at most [`LINGERING`] and throws it
/// away: a system resets a connection that is closed before, and may then throw away the answer that the visitor
/// has not read yet.
async fn close<S>(mut stream: S, unread: bool)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let sent = stream.shutdown().await;
    if unread && sent.is_ok() {
        let _ = timeout(LINGERING, copy(&mut stream, &mut sink())).await;
    }
}

/// Reports a connection that ended with `error`, unless that was the visitor's doing after a
/// request that was understood: they left, or were too slow.
fn closed_early(error: &hyper::Error, metrics: &impl Metrics) {
    if error.is_parse() {
        unreadable(metrics, error.is_parse_too_large());
    }
}

/// Speaks HTTP/2 over `stream`, within `budget`.
async fn http2<S, A, P, C, M>(
    stream: S,
    visit: Visit<A, P, C, M>,
    limits: &Limits,
    mut asked: Asked,
    budget: Arc<Budget>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    A: Current,
    P: RequestPhases,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    budget.begin();
    let site = Arc::clone(&visit.site);
    let counted = Arc::clone(&budget);
    let service =
        service_fn(move |request| handle(visit.clone(), Some(Budget::request(&counted)), request));
    let head = u32::try_from(limits.head_bytes).unwrap_or(u32::MAX);
    let mut connection = pin!(
        http2::Builder::new(TokioExecutor::new())
            .timer(TokioTimer::new())
            .max_concurrent_streams(limits.streams)
            .max_local_error_reset_streams(usize::from(limits.own_resets))
            .max_header_list_size(head)
            .max_send_buf_size(SEND_BUFFER)
            .initial_stream_window_size(WINDOW)
            .initial_connection_window_size(WINDOW)
            .serve_connection(TokioIo::new(stream), service)
    );
    let quiet = tokio::select! {
        ended = connection.as_mut() => return http2_ended(ended.is_err(), &budget, &site.metrics),
        () = asked.times(1) => None,
        quiet = budget.quiet() => Some(quiet),
    };
    if quiet == Some(Quiet::Unread) {
        // Nobody reads the answers, so nobody waits for them.
        return;
    }
    // Requests that are on their way are still answered. The server waits for its own time to stop.
    connection.as_mut().graceful_shutdown();
    let _ = match quiet {
        Some(_) => timeout(limits.unread, connection).await,
        None => Ok(connection.await),
    };
}

/// Records a connection of HTTP/2 that ended, if it `failed` for what its visitor did.
fn http2_ended(failed: bool, budget: &Budget, metrics: &impl Metrics) {
    if failed && budget.abusive() {
        connection_refused(metrics, "abusive");
    }
}

/// A connection that fails when nothing of an answer could be sent for `allowed`, as the visitor has
/// stopped reading, or when it is over its `budget`.
struct Progressing {
    stream: TcpStream,
    allowed: Duration,
    /// Runs while a write waits.
    stalled: Option<Pin<Box<Sleep>>>,
    budget: Arc<Budget>,
}

impl AsyncRead for Progressing {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        let read = ready!(Pin::new(&mut self.stream).poll_read(context, buffer));
        Poll::Ready(match read {
            Ok(()) => self
                .budget
                .read(buffer.filled().len().saturating_sub(before)),
            Err(error) => {
                self.budget.failed();
                Err(error)
            }
        })
    }
}

impl AsyncWrite for Progressing {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(context, bytes);
        if let Poll::Ready(written) = written {
            self.stalled = None;
            match &written {
                Ok(bytes) => self.budget.sent(*bytes),
                Err(_) => self.budget.failed(),
            }
            return Poll::Ready(written);
        }
        let allowed = self.allowed;
        self.stalled
            .get_or_insert_with(|| Box::pin(sleep(allowed)))
            .as_mut()
            .poll(context)
            .map(|()| {
                self.budget.failed();
                Err(io::ErrorKind::TimedOut.into())
            })
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
