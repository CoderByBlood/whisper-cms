//! One visitor's connection: its limits, and how it ends.

use std::io;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

use application::serving::Answers;
use application::telemetry::Metrics;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use jiff::Timestamp;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::time::{Sleep, sleep};

use crate::respond::{Site, handle, unreadable};
use crate::server::{Asked, Limits};

/// The least that `hyper` can be told to keep of a request's head.
const LEAST_HEAD: usize = 8 * 1024;

/// Answers the requests of one connection until it is closed, or the one in progress when the
/// server is `asked` to stop.
pub(crate) async fn serve<A, C, M>(
    stream: TcpStream,
    limits: Limits,
    site: Arc<Site<A, C, M>>,
    mut asked: Asked,
) where
    A: Answers,
    C: Fn() -> Timestamp + Send + Sync + 'static,
    M: Metrics + Send + Sync + 'static,
{
    // Answers are written whole, so waiting to fill a packet only delays them.
    let _ = stream.set_nodelay(true);
    let answering = Arc::clone(&site);
    let service = service_fn(move |request| handle(Arc::clone(&answering), request));
    let mut connection = pin!(
        http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(limits.head_time)
            .max_buf_size(limits.head_bytes.max(LEAST_HEAD))
            .serve_connection(
                TokioIo::new(Progressing {
                    stream,
                    allowed: limits.stalled,
                    stalled: None,
                }),
                service,
            )
    );
    let ended = tokio::select! {
        ended = connection.as_mut() => ended,
        () = asked.times(1) => {
            connection.as_mut().graceful_shutdown();
            connection.await
        }
    };
    if let Err(error) = ended {
        closed_early(&error, &site.metrics);
    }
}

/// Reports a connection that ended with `error`, unless that was the visitor's doing after a
/// request that was understood: they left, or were too slow.
fn closed_early(error: &hyper::Error, metrics: &impl Metrics) {
    if error.is_parse() {
        unreadable(metrics);
    } else if error.is_user() {
        file_cut_short(&error.to_string());
    }
}

/// Reports a file that could not be read to its end because of `error`.
fn file_cut_short(error: &str) {
    tracing::error!(error, "a file could not be read to its end");
}

/// A connection that fails when nothing of an answer could be sent for `allowed`: the visitor has
/// stopped reading.
struct Progressing {
    stream: TcpStream,
    allowed: Duration,
    /// Runs while a write waits.
    stalled: Option<Pin<Box<Sleep>>>,
}

impl AsyncRead for Progressing {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for Progressing {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(context, bytes);
        if written.is_ready() {
            self.stalled = None;
            return written;
        }
        let allowed = self.allowed;
        self.stalled
            .get_or_insert_with(|| Box::pin(sleep(allowed)))
            .as_mut()
            .poll(context)
            .map(|()| Err(io::ErrorKind::TimedOut.into()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}
